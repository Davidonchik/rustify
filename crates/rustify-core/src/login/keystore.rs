//! Android: the session is encrypted with an AES-GCM key that lives in the Android Keystore and
//! cannot be exported. Losing the key (e.g. after a restore to another device) makes the stored
//! session unreadable, so the user signs in again.

use super::SpotifyError;
use base64::{engine::general_purpose::STANDARD, Engine};
use jni::objects::{JByteArray, JObject, JValue};
use jni::{jni_sig, jni_str, Env, JavaVM};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::ffi::c_void;
use std::io;
use std::sync::OnceLock;
use zeroize::Zeroizing;

const KEY_ALIAS: &str = "rustify_session";
const IV_LEN: usize = 12;
const GCM_TAG_BITS: i32 = 128;
const ENCRYPT_MODE: i32 = 1;
const DECRYPT_MODE: i32 = 2;
/// KeyProperties.PURPOSE_ENCRYPT | KeyProperties.PURPOSE_DECRYPT
const PURPOSE_ENCRYPT_DECRYPT: i32 = 3;

static VM: OnceLock<JavaVM> = OnceLock::new();

/// Hands over the process's `JavaVM` (from the Android entry point). Must run before any session
/// is read or written.
pub fn set_java_vm(ptr: *mut c_void) {
    if ptr.is_null() {
        return;
    }
    // SAFETY: android-activity owns the VM for the whole life of the process.
    let vm = unsafe { JavaVM::from_raw(ptr.cast()) };
    let _ = VM.set(vm);
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum PrivateFile<T> {
    Protected {
        keystore_v1: String,
    },
    #[serde(skip_serializing)]
    Legacy(T),
}

pub(super) fn encode<T: Serialize>(value: &T) -> Result<Vec<u8>, SpotifyError> {
    let plaintext = Zeroizing::new(serde_json::to_vec(value)?);
    let sealed = with_env(|env| seal(env, &plaintext))?;
    Ok(serde_json::to_vec(&PrivateFile::<T>::Protected {
        keystore_v1: STANDARD.encode(&sealed),
    })?)
}

pub(super) fn decode<T: DeserializeOwned>(bytes: Vec<u8>) -> Result<(T, bool), SpotifyError> {
    let bytes = Zeroizing::new(bytes);
    match serde_json::from_slice(&bytes)? {
        PrivateFile::Protected { keystore_v1 } => {
            let sealed = STANDARD
                .decode(keystore_v1)
                .map_err(|_| io::Error::from(io::ErrorKind::InvalidData))?;
            if sealed.len() <= IV_LEN {
                return Err(io::Error::from(io::ErrorKind::InvalidData).into());
            }
            let plaintext = Zeroizing::new(with_env(|env| open(env, &sealed))?);
            Ok((serde_json::from_slice(&plaintext)?, false))
        }
        PrivateFile::Legacy(value) => Ok((value, true)),
    }
}

fn with_env<T>(
    f: impl FnOnce(&mut Env) -> jni::errors::Result<T>,
) -> Result<T, SpotifyError> {
    let vm = VM
        .get()
        .ok_or_else(|| io::Error::other("Android Keystore is not initialised"))?;
    vm.attach_current_thread(|env| f(env))
        .map_err(|e| SpotifyError::from(io::Error::other(e.to_string())))
}

/// Returns `iv || ciphertext`.
fn seal(env: &mut Env, plaintext: &[u8]) -> jni::errors::Result<Vec<u8>> {
    let key = secret_key(env)?;
    let transform = env.new_string("AES/GCM/NoPadding")?;
    let cipher_class = env.find_class(jni_str!("javax/crypto/Cipher"))?;
    let cipher = env
        .call_static_method(
            &cipher_class,
            jni_str!("getInstance"),
            jni_sig!("(Ljava/lang/String;)Ljavax/crypto/Cipher;"),
            &[JValue::Object(&transform)],
        )?
        .l()?;
    // With no IV given, the Keystore generates a fresh random one for every message.
    env.call_method(
        &cipher,
        jni_str!("init"),
        jni_sig!("(ILjava/security/Key;)V"),
        &[JValue::Int(ENCRYPT_MODE), JValue::Object(&key)],
    )?
    .v()?;
    let iv_obj = env
        .call_method(&cipher, jni_str!("getIV"), jni_sig!("()[B"), &[])?
        .l()?;
    let iv_array = env.cast_local::<JByteArray>(iv_obj)?;
    let iv = env.convert_byte_array(&iv_array)?;
    let input = env.byte_array_from_slice(plaintext)?;
    let out_obj = env
        .call_method(
            &cipher,
            jni_str!("doFinal"),
            jni_sig!("([B)[B"),
            &[JValue::Object(&input)],
        )?
        .l()?;
    let out_array = env.cast_local::<JByteArray>(out_obj)?;
    let mut sealed = iv;
    sealed.extend(env.convert_byte_array(&out_array)?);
    Ok(sealed)
}

fn open(env: &mut Env, sealed: &[u8]) -> jni::errors::Result<Vec<u8>> {
    let (iv, ciphertext) = sealed.split_at(IV_LEN);
    let key = secret_key(env)?;
    let transform = env.new_string("AES/GCM/NoPadding")?;
    let cipher_class = env.find_class(jni_str!("javax/crypto/Cipher"))?;
    let cipher = env
        .call_static_method(
            &cipher_class,
            jni_str!("getInstance"),
            jni_sig!("(Ljava/lang/String;)Ljavax/crypto/Cipher;"),
            &[JValue::Object(&transform)],
        )?
        .l()?;
    let iv_array = env.byte_array_from_slice(iv)?;
    let spec_class = env.find_class(jni_str!("javax/crypto/spec/GCMParameterSpec"))?;
    let spec = env.new_object(
        &spec_class,
        jni_sig!("(I[B)V"),
        &[JValue::Int(GCM_TAG_BITS), JValue::Object(&iv_array)],
    )?;
    env.call_method(
        &cipher,
        jni_str!("init"),
        jni_sig!("(ILjava/security/Key;Ljava/security/spec/AlgorithmParameterSpec;)V"),
        &[
            JValue::Int(DECRYPT_MODE),
            JValue::Object(&key),
            JValue::Object(&spec),
        ],
    )?
    .v()?;
    let input = env.byte_array_from_slice(ciphertext)?;
    let out_obj = env
        .call_method(
            &cipher,
            jni_str!("doFinal"),
            jni_sig!("([B)[B"),
            &[JValue::Object(&input)],
        )?
        .l()?;
    let out_array = env.cast_local::<JByteArray>(out_obj)?;
    env.convert_byte_array(&out_array)
}

/// Loads the Keystore entry, creating it on first use.
fn secret_key<'local>(env: &mut Env<'local>) -> jni::errors::Result<JObject<'local>> {
    let provider = env.new_string("AndroidKeyStore")?;
    let store_class = env.find_class(jni_str!("java/security/KeyStore"))?;
    let store = env
        .call_static_method(
            &store_class,
            jni_str!("getInstance"),
            jni_sig!("(Ljava/lang/String;)Ljava/security/KeyStore;"),
            &[JValue::Object(&provider)],
        )?
        .l()?;
    let null = JObject::null();
    env.call_method(
        &store,
        jni_str!("load"),
        jni_sig!("(Ljava/io/InputStream;[C)V"),
        &[JValue::Object(&null), JValue::Object(&null)],
    )?
    .v()?;

    let alias = env.new_string(KEY_ALIAS)?;
    let exists = env
        .call_method(
            &store,
            jni_str!("containsAlias"),
            jni_sig!("(Ljava/lang/String;)Z"),
            &[JValue::Object(&alias)],
        )?
        .z()?;
    if !exists {
        create_key(env, &alias)?;
    }
    env.call_method(
        &store,
        jni_str!("getKey"),
        jni_sig!("(Ljava/lang/String;[C)Ljava/security/Key;"),
        &[JValue::Object(&alias), JValue::Object(&null)],
    )?
    .l()
}

fn create_key(env: &mut Env, alias: &JObject) -> jni::errors::Result<()> {
    let builder_class = env.find_class(jni_str!(
        "android/security/keystore/KeyGenParameterSpec$Builder"
    ))?;
    let builder = env.new_object(
        &builder_class,
        jni_sig!("(Ljava/lang/String;I)V"),
        &[JValue::Object(alias), JValue::Int(PURPOSE_ENCRYPT_DECRYPT)],
    )?;
    let string_class = env.find_class(jni_str!("java/lang/String"))?;

    let modes = env.new_object_array(1, &string_class, JObject::null())?;
    let gcm = env.new_string("GCM")?;
    modes.set_element(env, 0, &gcm)?;
    let builder = env
        .call_method(
            &builder,
            jni_str!("setBlockModes"),
            jni_sig!("([Ljava/lang/String;)Landroid/security/keystore/KeyGenParameterSpec$Builder;"),
            &[JValue::Object(&modes)],
        )?
        .l()?;

    let paddings = env.new_object_array(1, &string_class, JObject::null())?;
    let none = env.new_string("NoPadding")?;
    paddings.set_element(env, 0, &none)?;
    let builder = env
        .call_method(
            &builder,
            jni_str!("setEncryptionPaddings"),
            jni_sig!("([Ljava/lang/String;)Landroid/security/keystore/KeyGenParameterSpec$Builder;"),
            &[JValue::Object(&paddings)],
        )?
        .l()?;
    let spec = env
        .call_method(
            &builder,
            jni_str!("build"),
            jni_sig!("()Landroid/security/keystore/KeyGenParameterSpec;"),
            &[],
        )?
        .l()?;

    let generator_class = env.find_class(jni_str!("javax/crypto/KeyGenerator"))?;
    let algorithm = env.new_string("AES")?;
    let provider = env.new_string("AndroidKeyStore")?;
    let generator = env
        .call_static_method(
            &generator_class,
            jni_str!("getInstance"),
            jni_sig!("(Ljava/lang/String;Ljava/lang/String;)Ljavax/crypto/KeyGenerator;"),
            &[JValue::Object(&algorithm), JValue::Object(&provider)],
        )?
        .l()?;
    env.call_method(
        &generator,
        jni_str!("init"),
        jni_sig!("(Ljava/security/spec/AlgorithmParameterSpec;)V"),
        &[JValue::Object(&spec)],
    )?
    .v()?;
    env.call_method(
        &generator,
        jni_str!("generateKey"),
        jni_sig!("()Ljavax/crypto/SecretKey;"),
        &[],
    )?;
    Ok(())
}

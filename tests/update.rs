use std::fs;

use ed25519_dalek::{Signer as _, SigningKey};
use knox_launcher::update::{UpdateError, UpdateManifest, apply, check, is_newer, verify_manifest};
use tempfile::TempDir;

const URL: &str = "https://example.test/knox-launcher-1.2.3.tar.gz";
const SHA_ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

fn signing_key() -> SigningKey {
    SigningKey::from_bytes(&[7u8; 32])
}

fn public_hex(key: &SigningKey) -> String {
    hex::encode(key.verifying_key().to_bytes())
}

fn signature_hex(bytes: &[u8], key: &SigningKey) -> String {
    hex::encode(key.sign(bytes).to_bytes())
}

fn manifest_bytes(version: &str) -> Vec<u8> {
    serde_json::to_vec(&UpdateManifest {
        version: version.to_owned(),
        kind: "linux-appimage".to_owned(),
        url: URL.to_owned(),
        sha256: SHA_ABC.to_owned(),
    })
    .expect("serialize manifest")
}

#[test]
fn verify_manifest_should_accept_a_valid_detached_signature() {
    let key = signing_key();
    let bytes = manifest_bytes("1.2.3");
    let signature = signature_hex(&bytes, &key);

    let manifest = verify_manifest(&bytes, &signature, &public_hex(&key)).expect("verify manifest");

    assert_eq!(manifest.version, "1.2.3");
    assert_eq!(manifest.url, URL);
    assert_eq!(manifest.sha256, SHA_ABC);
}

#[test]
fn verify_manifest_should_reject_a_signature_from_another_key() {
    let key = signing_key();
    let other = SigningKey::from_bytes(&[8u8; 32]);
    let bytes = manifest_bytes("1.2.3");
    let signature = signature_hex(&bytes, &key);

    let error =
        verify_manifest(&bytes, &signature, &public_hex(&other)).expect_err("wrong key must fail");

    assert!(matches!(error, UpdateError::Signature { .. }));
    assert!(error.to_string().contains("signature"));
}

#[test]
fn verify_manifest_should_reject_tampered_bytes() {
    let key = signing_key();
    let bytes = manifest_bytes("1.2.3");
    let signature = signature_hex(&bytes, &key);
    let tampered = manifest_bytes("1.2.4");

    let error =
        verify_manifest(&tampered, &signature, &public_hex(&key)).expect_err("tamper must fail");

    assert!(matches!(error, UpdateError::Signature { .. }));
}

#[test]
fn verify_manifest_should_reject_invalid_signature_hex() {
    let key = signing_key();
    let bytes = manifest_bytes("1.2.3");

    let error = verify_manifest(&bytes, "zzzz", &public_hex(&key)).expect_err("bad hex must fail");

    assert!(matches!(error, UpdateError::Signature { .. }));
    assert!(error.to_string().contains("hex"));
}

#[test]
fn verify_manifest_should_reject_invalid_public_key_hex() {
    let key = signing_key();
    let bytes = manifest_bytes("1.2.3");
    let signature = signature_hex(&bytes, &key);

    let error = verify_manifest(&bytes, &signature, "07").expect_err("short key must fail");

    assert!(matches!(error, UpdateError::Signature { .. }));
    assert!(error.to_string().contains("public key"));
}

#[test]
fn verify_manifest_should_reject_malformed_json() {
    let key = signing_key();
    let bytes = b"{not json";
    let signature = signature_hex(bytes, &key);

    let error =
        verify_manifest(bytes, &signature, &public_hex(&key)).expect_err("invalid JSON must fail");

    assert!(matches!(error, UpdateError::Json { .. }));
}

#[test]
fn verify_manifest_should_reject_extra_fields() {
    let key = signing_key();
    let bytes = br#"{"version":"1.2.3","url":"u","sha256":"h","extra":1}"#;
    let signature = signature_hex(bytes, &key);

    let error =
        verify_manifest(bytes, &signature, &public_hex(&key)).expect_err("extra field must fail");

    assert!(matches!(error, UpdateError::Json { .. }));
}

#[test]
fn is_newer_should_compare_the_patch_component() {
    assert!(is_newer("1.2.2", "1.2.3"));
}

#[test]
fn is_newer_should_compare_a_missing_patch_as_zero() {
    assert!(is_newer("1.2.9", "1.3"));
}

#[test]
fn is_newer_should_compare_numeric_components_not_strings() {
    assert!(is_newer("1.99.99", "2.0.0"));
}

#[test]
fn is_newer_should_reject_an_equal_version() {
    assert!(!is_newer("1.2.3", "1.2.3"));
}

#[test]
fn is_newer_should_ignore_a_non_numeric_suffix() {
    assert!(!is_newer("1.2.3", "1.2.3-beta"));
    assert!(is_newer("1.2.3-beta", "1.2.4"));
}

#[test]
fn check_should_return_a_verified_update_for_a_newer_version() {
    let key = signing_key();
    let bytes = manifest_bytes("1.2.3");
    let signature = signature_hex(&bytes, &key);

    let verified = check(&bytes, &signature, &public_hex(&key), "1.2.2").expect("check");

    assert_eq!(verified.manifest.version, "1.2.3");
    assert_eq!(verified.current, "1.2.2");
}

#[test]
fn check_should_reject_an_equal_version() {
    let key = signing_key();
    let bytes = manifest_bytes("1.2.3");
    let signature = signature_hex(&bytes, &key);

    let error =
        check(&bytes, &signature, &public_hex(&key), "1.2.3").expect_err("equal version must fail");

    assert!(matches!(error, UpdateError::NotNewer { .. }));
    assert!(error.to_string().contains("not newer"));
}

#[test]
fn check_should_reject_an_older_version() {
    let key = signing_key();
    let bytes = manifest_bytes("1.2.3");
    let signature = signature_hex(&bytes, &key);

    let error =
        check(&bytes, &signature, &public_hex(&key), "2.0.0").expect_err("older version must fail");

    assert!(matches!(error, UpdateError::NotNewer { .. }));
}

#[test]
fn apply_should_replace_the_executable_and_keep_the_backup() {
    let temp = TempDir::new().expect("tempdir");
    let bin = temp.path().join("bin");
    fs::create_dir_all(&bin).expect("create bin");
    let exe = bin.join("knox-launcher");
    fs::write(&exe, b"old binary").expect("write executable");
    let downloaded = temp.path().join("download");
    fs::write(&downloaded, b"new binary").expect("write download");
    let backup_dir = temp.path().join("backups");

    let backup = apply(&exe, &downloaded, &backup_dir).expect("apply");

    assert_eq!(backup, backup_dir.join("knox-launcher-backup"));
    assert_eq!(&fs::read(&exe).expect("read executable")[..], b"new binary");
    assert_eq!(&fs::read(&backup).expect("read backup")[..], b"old binary");
    assert!(!bin.join("knox-launcher.new").exists());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = fs::metadata(&exe).expect("metadata").permissions().mode();
        assert_ne!(mode & 0o111, 0);
    }
}

#[test]
fn apply_should_restore_the_backup_when_the_destination_is_missing() {
    let temp = TempDir::new().expect("tempdir");
    let bin = temp.path().join("bin");
    fs::create_dir_all(&bin).expect("create bin");
    let exe = bin.join("knox-launcher");
    fs::write(&exe, b"old binary").expect("write executable");
    let downloaded = temp.path().join("download");
    fs::write(&downloaded, b"new binary").expect("write download");
    let backup_dir = temp.path().join("backups");
    let backup = apply(&exe, &downloaded, &backup_dir).expect("first apply");
    fs::remove_file(&exe).expect("remove installed executable");
    let second = temp.path().join("second-download");
    fs::write(&second, b"second binary").expect("write second download");

    let error = apply(&exe, &second, &backup_dir).expect_err("missing destination must fail");

    assert!(matches!(error, UpdateError::Io { .. }));
    assert_eq!(&fs::read(&exe).expect("restored executable")[..], b"old binary");
    assert!(!backup.exists());
    assert!(!bin.join("knox-launcher.new").exists());
}

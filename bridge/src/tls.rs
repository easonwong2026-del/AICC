use crate::storage;
use base64::{engine::general_purpose::STANDARD, Engine};
use rustls::crypto::{ring, CryptoProvider};
use rustls::pki_types::{pem::PemObject, CertificateDer, PrivateKeyDer, UnixTime};
use rustls::server::ParsedCertificate;
use rustls::{CipherSuite, RootCertStore, ServerConfig, SupportedProtocolVersion};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::fs::Permissions;
use std::io::{self, Read};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const PROTOCOL_VERSION: u8 = 2;
const VERSIONS: &[&SupportedProtocolVersion] = &[&rustls::version::TLS13, &rustls::version::TLS12];
const FILE_LIMIT: u64 = 64 * 1024;

pub struct Identity {
    pub config: Arc<ServerConfig>,
    pub ca_pem: String,
    pub metadata: Value,
}

pub fn provider() -> CryptoProvider {
    let mut provider = ring::default_provider();
    provider.cipher_suites.retain(|suite| match suite.suite() {
        CipherSuite::TLS13_AES_256_GCM_SHA384
        | CipherSuite::TLS13_AES_128_GCM_SHA256
        | CipherSuite::TLS13_CHACHA20_POLY1305_SHA256
        | CipherSuite::TLS_ECDHE_ECDSA_WITH_AES_256_GCM_SHA384
        | CipherSuite::TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256
        | CipherSuite::TLS_ECDHE_ECDSA_WITH_CHACHA20_POLY1305_SHA256
        | CipherSuite::TLS_ECDHE_RSA_WITH_AES_256_GCM_SHA384
        | CipherSuite::TLS_ECDHE_RSA_WITH_AES_128_GCM_SHA256
        | CipherSuite::TLS_ECDHE_RSA_WITH_CHACHA20_POLY1305_SHA256 => true,
        _ => false,
    });
    provider
}

pub fn self_test() -> Result<(), rustls::Error> {
    for version in VERSIONS {
        ServerConfig::builder_with_provider(Arc::new(provider()))
            .with_protocol_versions(&[version])?
            .with_no_client_auth();
    }
    Ok(())
}

fn directory(root: &Path) -> io::Result<PathBuf> {
    let current = root.join("current");
    if current
        .symlink_metadata()
        .is_ok_and(|meta| meta.is_symlink())
    {
        if let Ok(target) = current.canonicalize() {
            if target.is_dir() {
                return Ok(target);
            }
        }
    }
    root.canonicalize()
}

fn invalid(reason: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason)
}

pub fn load(root: &Path) -> io::Result<Identity> {
    let root = directory(root)?;
    let metadata: Value = serde_json::from_slice(&storage::read_file(
        &root.join("identity.json"),
        FILE_LIMIT,
    )?)
    .map_err(|_| invalid("invalid TLS metadata"))?;
    let pin = metadata["spki"]
        .as_str()
        .ok_or_else(|| invalid("missing SPKI pin"))?;
    if pin.len() != 44
        || !pin.ends_with('=')
        || !STANDARD.decode(pin).is_ok_and(|bytes| bytes.len() == 32)
    {
        return Err(invalid("invalid SPKI pin"));
    }
    let ca_bytes = storage::read_file(&root.join("ca.pem"), FILE_LIMIT)?;
    let ca_pem = String::from_utf8(ca_bytes).map_err(|_| invalid("invalid CA PEM"))?;
    let ca =
        CertificateDer::from_pem_slice(ca_pem.as_bytes()).map_err(|_| invalid("invalid CA PEM"))?;
    let parsed_ca =
        ParsedCertificate::try_from(&ca).map_err(|_| invalid("invalid CA certificate"))?;
    if pin != STANDARD.encode(Sha256::digest(parsed_ca.subject_public_key_info().as_ref())) {
        return Err(invalid("CA SPKI does not match identity"));
    }

    let pem = storage::read_file(&root.join("server.pem"), FILE_LIMIT)?;
    let chain = CertificateDer::pem_slice_iter(&pem)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| invalid("invalid server chain"))?;
    let (leaf, intermediates) = chain
        .split_first()
        .ok_or_else(|| invalid("empty server chain"))?;
    let parsed_leaf =
        ParsedCertificate::try_from(leaf).map_err(|_| invalid("invalid server certificate"))?;
    if parsed_leaf.subject_public_key_info() == parsed_ca.subject_public_key_info() {
        return Err(invalid("server certificate reuses the CA key"));
    }
    let mut roots = RootCertStore::empty();
    roots
        .add(ca)
        .map_err(|_| invalid("invalid CA certificate"))?;
    let provider = Arc::new(provider());
    rustls::client::verify_server_cert_signed_by_trust_anchor(
        &parsed_leaf,
        &roots,
        intermediates,
        UnixTime::now(),
        provider.signature_verification_algorithms.all,
    )
    .map_err(|_| invalid("server certificate cannot be verified against CA"))?;

    let key_file = storage::open_regular(&root.join("server.key"))?;
    if key_file.metadata()?.permissions().mode() & 0o077 != 0 {
        key_file.set_permissions(Permissions::from_mode(0o600))?;
    }
    let mut pem_key = Vec::new();
    key_file.take(FILE_LIMIT + 1).read_to_end(&mut pem_key)?;
    let key = PrivateKeyDer::from_pem_slice(&pem_key);
    pem_key.fill(0);
    if pem_key.len() as u64 > FILE_LIMIT {
        return Err(invalid("server key exceeds size limit"));
    }
    let key = key.map_err(|_| invalid("invalid server key"))?;
    let config = ServerConfig::builder_with_provider(provider)
        .with_protocol_versions(VERSIONS)
        .and_then(|builder| builder.with_no_client_auth().with_single_cert(chain, key))
        .map_err(|_| invalid("server chain and key are incompatible"))?;

    Ok(Identity {
        config: Arc::new(config),
        ca_pem,
        metadata,
    })
}

impl Identity {
    pub fn summary(&self, port: u16) -> Value {
        json!({"port": port, "protocol_version": PROTOCOL_VERSION,
           "spki": self.metadata["spki"], "generation": self.metadata["generation"],
           "not_after": self.metadata["not_after"], "sans": self.metadata["sans"].as_array().cloned().unwrap_or_default(),
           "openssl": "", "tls_library": "rustls", "tls13_compiled": true,
           "minimum": "TLSv1.2", "maximum": "TLSv1.3", "tls13_suites": 3})
    }
}

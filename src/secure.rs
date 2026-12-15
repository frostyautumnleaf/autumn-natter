// The encryption of everything that goes from one computer to another: the page of the remote
// mode, and the link that lends models.
//
// Both are TLS 1.3 and nothing older, with a key exchange that stays secret against a quantum
// computer as well (X25519MLKEM768) and AES with a 256 bit key. The host makes a certificate of
// its own the first time it serves, and keeps it. No authority vouches for such a certificate,
// so who is at the other end is settled by the user: a browser shows the fingerprint to compare,
// and the link shows a code on both computers that only matches when nothing sits between them.

use std::io::Write;
use std::net::IpAddr;
use std::path::Path;
use std::sync::{Arc, OnceLock};

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::aws_lc_rs::{self, cipher_suite, kx_group};
use rustls::crypto::CryptoProvider;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, ServerConfig, SignatureScheme};
use sha2::{Digest, Sha256};

pub type Fingerprint = [u8; 32];

// What a browser may be answered with. The first key exchange is the one every current browser
// takes; the two after it are for browsers that do not have it yet, and are strong against every
// computer there is today. An active intruder cannot force the weaker one: TLS 1.3 signs the
// whole of the handshake.
fn server_provider() -> CryptoProvider {
    CryptoProvider {
        cipher_suites: vec![
            cipher_suite::TLS13_AES_256_GCM_SHA384,
            cipher_suite::TLS13_CHACHA20_POLY1305_SHA256,
        ],
        kx_groups: vec![kx_group::X25519MLKEM768, kx_group::X25519, kx_group::SECP384R1],
        ..aws_lc_rs::default_provider()
    }
}

// Both ends of the link are this program, so it offers the strongest of each and nothing else.
fn link_provider() -> CryptoProvider {
    CryptoProvider {
        cipher_suites: vec![cipher_suite::TLS13_AES_256_GCM_SHA384],
        kx_groups: vec![kx_group::X25519MLKEM768],
        ..aws_lc_rs::default_provider()
    }
}

// The certificate of this host and the key behind it.
pub struct Identity {
    cert: Vec<u8>,
    key: Vec<u8>,
}

impl Identity {
    // The one kept in `folder`, or a new one made and kept there. `names` are the addresses the
    // host is reached by when the certificate is made.
    pub fn open(folder: &Path, names: &[String]) -> Result<Identity, String> {
        let (cert_at, key_at) = (folder.join("cert.der"), folder.join("key.der"));
        if let (Ok(cert), Ok(key)) = (std::fs::read(&cert_at), std::fs::read(&key_at)) {
            let made = Identity { cert, key };
            // A pair that does not belong together, as after half a write, is made again.
            if made.server_config().is_ok() {
                return Ok(made);
            }
        }
        let made = Identity::make(names)?;
        private_folder(folder).map_err(|problem| format!("cannot make {}: {problem}", folder.display()))?;
        for (place, bytes) in [(&key_at, &made.key), (&cert_at, &made.cert)] {
            write_private(place, bytes)
                .map_err(|problem| format!("cannot write {}: {problem}", place.display()))?;
        }
        Ok(made)
    }

    fn make(names: &[String]) -> Result<Identity, String> {
        let said = |problem: rcgen::Error| format!("cannot make a certificate: {problem}");
        let mut params = rcgen::CertificateParams::new(names.to_vec()).map_err(said)?;
        params.distinguished_name = rcgen::DistinguishedName::new();
        params.distinguished_name.push(rcgen::DnType::CommonName, "Autumn Natter");
        params.not_before = rcgen::date_time_ymd(2025, 1, 1);
        params.not_after = rcgen::date_time_ymd(2045, 1, 1);
        params.key_usages = vec![rcgen::KeyUsagePurpose::DigitalSignature];
        params.extended_key_usages = vec![rcgen::ExtendedKeyUsagePurpose::ServerAuth];
        let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P384_SHA384).map_err(said)?;
        let cert = params.self_signed(&key).map_err(said)?;
        Ok(Identity { cert: cert.der().to_vec(), key: key.serialize_der() })
    }

    pub fn fingerprint(&self) -> Fingerprint {
        Sha256::digest(&self.cert).into()
    }

    pub fn server_config(&self) -> Result<Arc<ServerConfig>, String> {
        let said = |problem: rustls::Error| format!("cannot set up the encryption: {problem}");
        let mut config = ServerConfig::builder_with_provider(Arc::new(server_provider()))
            .with_protocol_versions(&[&rustls::version::TLS13])
            .map_err(said)?
            .with_no_client_auth()
            .with_single_cert(
                vec![CertificateDer::from(self.cert.clone())],
                PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(self.key.clone())),
            )
            .map_err(said)?;
        config.ignore_client_order = true;
        config.alpn_protocols = vec![b"http/1.1".to_vec()];
        Ok(Arc::new(config))
    }
}

fn private_folder(folder: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

// Write a file only its owner may read.
pub fn write_private(place: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(place)?.write_all(bytes)
}

// The addresses a certificate is made out to.
pub fn names_of(address: IpAddr) -> Vec<String> {
    let mut names = vec![String::from("localhost"), String::from("127.0.0.1"), String::from("::1")];
    let own = address.to_string();
    if !names.contains(&own) {
        names.push(own);
    }
    names
}

// The fingerprint as a browser writes it, to be compared by eye.
pub fn written(print: &Fingerprint) -> String {
    print.iter().map(|byte| format!("{byte:02X}")).collect::<Vec<_>>().join(":")
}

// The code of one request of the link: of the certificate and of that request. A computer in
// the middle has a certificate of its own, so the two ends then work out different codes, and 64
// bits are too many to search for a request that gives the same one in the time it waits.
pub fn link_code(print: &Fingerprint, request: &str) -> String {
    let mut hash = Sha256::new();
    hash.update(b"autumn-natter link code");
    hash.update(print);
    hash.update(request.as_bytes());
    let made = hash.finalize();
    made[..8]
        .chunks(2)
        .map(|pair| format!("{:02X}{:02X}", pair[0], pair[1]))
        .collect::<Vec<_>>()
        .join("-")
}

// The certificate of the host as the first connection showed it. Every later connection has to
// show the same one, and has to prove it holds the key of it.
#[derive(Debug)]
pub struct Pin {
    held: OnceLock<Fingerprint>,
    provider: CryptoProvider,
}

impl Pin {
    pub fn seen(&self) -> Option<Fingerprint> {
        self.held.get().copied()
    }
}

impl ServerCertVerifier for Pin {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let shown: Fingerprint = Sha256::digest(end_entity.as_ref()).into();
        if *self.held.get_or_init(|| shown) == shown {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(rustls::Error::General(String::from("the certificate of the host changed")))
        }
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Err(rustls::Error::General(String::from("only TLS 1.3 is used")))
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.provider.signature_verification_algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider.signature_verification_algorithms.supported_schemes()
    }
}

// The settings of the client end of the link, and the pin they hold to.
pub fn link_client() -> (Arc<ClientConfig>, Arc<Pin>) {
    let pin = Arc::new(Pin { held: OnceLock::new(), provider: link_provider() });
    let config = ClientConfig::builder_with_provider(Arc::new(link_provider()))
        .with_protocol_versions(&[&rustls::version::TLS13])
        .expect("the provider has TLS 1.3")
        .dangerous()
        .with_custom_certificate_verifier(pin.clone())
        .with_no_client_auth();
    (Arc::new(config), pin)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_identity_is_kept_and_read_again() {
        let folder = std::env::temp_dir().join(format!("autumn-identity-{}", crate::store::new_id()));
        let names = names_of("192.168.1.20".parse().unwrap());
        let first = Identity::open(&folder, &names).expect("made");
        let again = Identity::open(&folder, &names).expect("read");
        assert_eq!(first.fingerprint(), again.fingerprint());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |name: &str| std::fs::metadata(folder.join(name)).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode("key.der"), 0o600);
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_code_follows_both_the_certificate_and_the_request() {
        let one = link_code(&[1; 32], "request");
        assert_eq!(one.len(), 19);
        assert_eq!(one, link_code(&[1; 32], "request"));
        assert_ne!(one, link_code(&[2; 32], "request"));
        assert_ne!(one, link_code(&[1; 32], "another"));
    }
}

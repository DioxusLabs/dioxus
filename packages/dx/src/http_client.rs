//! HTTP clients for dx's own requests.
//!
//! dx uses reqwest's `rustls-no-provider` feature with _ring_ and bundled webpki roots.
//! On Linux, the updater also loads system CA certificates.

use std::sync::{Arc, LazyLock};

/// Installs _ring_ as the process-wide rustls crypto provider, unless one is already installed.
///
/// Clients that don't use [`tls_config`] (for example ones that accept invalid local certs) fall
/// back to the process-wide provider, and reqwest panics if none is installed.
pub(crate) fn install_crypto_provider() {
    let _ = rustls::crypto::ring::default_provider().install_default();
}

fn bundled_roots() -> rustls::RootCertStore {
    rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned())
}

#[cfg(target_os = "linux")]
fn add_system_roots(roots: &mut rustls::RootCertStore, mut system: rustls::RootCertStore) {
    // Keep the bundled anchor's name constraints when the system has the same CA.
    system.roots.retain(|root| {
        !roots.roots.iter().any(|bundled| {
            bundled.subject == root.subject
                && bundled.subject_public_key_info == root.subject_public_key_info
        })
    });
    roots.extend(system.roots);
}

fn tls_config(roots: rustls::RootCertStore) -> rustls::ClientConfig {
    let mut config = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .expect("ring supports the default TLS versions")
    .with_root_certificates(roots)
    .with_no_client_auth();
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    config
}

/// A client builder with dx's TLS settings applied.
pub(crate) fn builder() -> reqwest::ClientBuilder {
    reqwest::Client::builder().tls_backend_preconfigured(tls_config(bundled_roots()))
}

/// The shared async client for downloads and API requests.
pub(crate) fn client() -> &'static reqwest::Client {
    static CLIENT: LazyLock<reqwest::Client> =
        LazyLock::new(|| builder().build().expect("failed to build HTTP client"));
    &CLIENT
}

/// A blocking client for update requests. Create it off the async runtime.
pub(crate) fn blocking_client() -> reqwest::Result<reqwest::blocking::Client> {
    let roots = bundled_roots();
    #[cfg(target_os = "linux")]
    let roots = {
        let native = rustls_native_certs::load_native_certs();
        for error in native.errors {
            tracing::debug!(%error, "Failed to load a native CA certificate");
        }
        let mut system = rustls::RootCertStore::empty();
        system.add_parsable_certificates(native.certs);
        let mut roots = roots;
        add_system_roots(&mut roots, system);
        roots
    };

    reqwest::blocking::Client::builder()
        .tls_backend_preconfigured(tls_config(roots))
        .build()
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use rustls::pki_types::{Der, TrustAnchor};

    #[test]
    fn keeps_bundled_constraints_when_adding_system_roots() {
        let bundled = TrustAnchor {
            subject: Der::from_slice(b"subject"),
            subject_public_key_info: Der::from_slice(b"key"),
            name_constraints: Some(Der::from_slice(b"name constraints")),
        };
        let system_duplicate = TrustAnchor {
            name_constraints: None,
            ..bundled.clone()
        };
        let system_other = TrustAnchor {
            subject_public_key_info: Der::from_slice(b"different key"),
            ..system_duplicate.clone()
        };
        let mut roots = rustls::RootCertStore::from_iter([bundled.clone()]);
        let system = rustls::RootCertStore::from_iter([system_duplicate, system_other.clone()]);

        add_system_roots(&mut roots, system);

        assert_eq!(roots.roots, [bundled, system_other]);
    }
}

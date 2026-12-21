use super::*;
use rcgen::{
    BasicConstraints, CertificateParams, CertifiedIssuer, DnType, IsCa, KeyPair, date_time_ymd,
};
use rustls::{ServerConfig, pki_types::PrivatePkcs8KeyDer};
use tokio_rustls::{TlsAcceptor, TlsConnector};

fn issuer(
    name: &str,
    parent: Option<&CertifiedIssuer<'_, KeyPair>>,
) -> CertifiedIssuer<'static, KeyPair> {
    let mut params = CertificateParams::default();
    params.distinguished_name.push(DnType::CommonName, name);
    params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    let key = KeyPair::generate().unwrap();
    match parent {
        Some(parent) => CertifiedIssuer::signed_by(params, key, parent).unwrap(),
        None => CertifiedIssuer::self_signed(params, key).unwrap(),
    }
}

fn camera(serial: &str, ca: &CertifiedIssuer<'_, KeyPair>) -> TlsAcceptor {
    let mut params = CertificateParams::default();
    params
        .distinguished_name
        .push(DnType::CommonName, format!("axis-{serial}-eccp256-1"));
    params.not_before = date_time_ymd(2024, 1, 1);
    params.not_after = date_time_ymd(9999, 12, 31);
    let key = KeyPair::generate().unwrap();
    let leaf = params.signed_by(&key, ca).unwrap();
    // The device serves just its leaf. Leo supplies the missing intermediate.
    let server = ServerConfig::builder()
        .with_no_client_auth()
        .with_single_cert(
            vec![leaf.der().clone()],
            PrivatePkcs8KeyDer::from(key.serialize_der()).into(),
        )
        .unwrap();
    TlsAcceptor::from(Arc::new(server))
}

async fn connect(
    client: &TlsConnector,
    ip: &'static str,
    camera: TlsAcceptor,
) -> std::io::Result<()> {
    let (a, b) = tokio::io::duplex(16 * 1024);
    let name = ServerName::try_from(ip).unwrap();
    tokio::try_join!(client.connect(name, a), camera.accept(b))?;
    Ok(())
}

#[tokio::test]
async fn one_client_authenticates_distinct_factory_ids_without_web_hostnames() {
    let root = issuer("Factory root", None);
    let ca = issuer("Factory intermediate", Some(&root));
    let mut roots = RootCertStore::empty();
    roots.add(root.der().clone()).unwrap();
    let config = with_device_ids(roots, vec![ca.der().clone()]).unwrap();
    let client = TlsConnector::from(Arc::new(config));
    connect(&client, "192.168.1.1", camera("000000000001", &ca))
        .await
        .unwrap();
    connect(&client, "192.168.1.2", camera("000000000002", &ca))
        .await
        .unwrap();
}

#[tokio::test]
async fn a_factory_style_name_alone_does_not_authorize_a_camera() {
    let client = TlsConnector::from(Arc::new(config().unwrap()));
    let other = issuer("Other issuer", None);
    assert!(
        connect(&client, "192.168.1.1", camera("000000000001", &other))
            .await
            .is_err()
    );
}

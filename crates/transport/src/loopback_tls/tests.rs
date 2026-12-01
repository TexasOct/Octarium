use super::*;
use tokio::net::TcpListener;

async fn accepted(listener: &TcpListener, server: &Server, client: Client) -> bool {
    let accept = async {
        let (socket, _) = tokio::time::timeout(HANDSHAKE_TIMEOUT, listener.accept())
            .await
            .expect("the TLS client dials the listener")
            .unwrap();
        server.acceptor().accept(socket).await.is_ok()
    };
    // TLS 1.3 clients can finish their side of the handshake before seeing a
    // server rejection. Assert admission at the server's application boundary.
    let (accepted, _) = tokio::join!(accept, client.connect(Duration::from_secs(2)));
    accepted
}

#[tokio::test]
async fn secure_listener_requires_mutually_trusted_certificate_identities() {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = Server::generate().unwrap();
    let other = Server::generate().unwrap();
    let enroll = |root: &Server, issuer: &Server| {
        let (key, csr) = ClientKey::generate().unwrap();
        key.enroll(
            port,
            root.certificate().to_vec(),
            issuer.issue(&csr).unwrap(),
        )
        .unwrap()
    };
    assert!(accepted(&listener, &server, enroll(&server, &server)).await);
    assert!(!accepted(&listener, &server, enroll(&other, &server)).await);
    assert!(!accepted(&listener, &server, enroll(&server, &other)).await);

    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mut config = ClientConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .unwrap()
        .with_root_certificates(trust(server.server_cert.clone()).unwrap())
        .with_no_client_auth();
    config.alpn_protocols = vec![ALPN.to_vec()];
    let no_certificate = Client {
        port,
        connector: TlsConnector::from(Arc::new(config)),
    };
    assert!(!accepted(&listener, &server, no_certificate).await);
}

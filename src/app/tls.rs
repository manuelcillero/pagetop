//! HTTPS sin *proxy* inverso (*feature* `tls`): el certificado de `[server.tls]`, la escucha de
//! conexiones TLS, HSTS y la redirección de HTTP a HTTPS.

use crate::global::{TlsMode, TlsSettings};
use crate::web::http::uri::Authority;
use crate::web::http::{HeaderMap, HeaderValue, StatusCode, Uri, header};
use crate::{BoxError, global, trace};

use axum::response::{IntoResponse, Response};
use chrono::Datelike;
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinSet;
use tokio_rustls::TlsAcceptor;
use tokio_rustls::rustls::client::WebPkiServerVerifier;
use tokio_rustls::rustls::client::danger::ServerCertVerifier;
use tokio_rustls::rustls::crypto::{CryptoProvider, aws_lc_rs};
use tokio_rustls::rustls::pki_types::pem::PemObject;
use tokio_rustls::rustls::pki_types::{
    CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime,
};
use tokio_rustls::rustls::{self, RootCertStore, ServerConfig};
use tokio_rustls::server::TlsStream;
use tower_http::set_header::SetResponseHeaderLayer;

use std::fs;
use std::io::{self, Write};
use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

// Tiempo máximo para el saludo TLS de cada conexión.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);

// Archivos del certificado autofirmado, dentro de `dir`.
const SELF_SIGNED_CERT: &str = "self-signed.pem";
const SELF_SIGNED_KEY: &str = "self-signed.key";

// Nombres que lleva siempre el certificado autofirmado.
const LOCAL_NAMES: [&str; 3] = ["localhost", "127.0.0.1", "::1"];

// Validez del certificado autofirmado: la máxima que admiten macOS e iOS en un certificado de
// servidor, también en uno instalado a mano como de confianza.
const SELF_SIGNED_DAYS: u64 = 825;

// Días que deben quedarle al certificado autofirmado para reutilizarlo al arrancar.
const RENEW_DAYS: u64 = 30;

// **< Certificado >********************************************************************************

// Configuración TLS del servidor según `[server.tls]`, o `None` si no atiende HTTPS.
pub(crate) fn server_config(tls: &TlsSettings) -> Result<Option<Arc<ServerConfig>>, BoxError> {
    // El proveedor se indica siempre: si otra dependencia de la aplicación activara también el de
    // `ring`, rustls no sabría cuál usar por defecto. El de `aws-lc-rs` prefiere además el
    // intercambio de claves poscuántico (`X25519MLKEM768`) con los navegadores que lo ofrecen.
    let provider = Arc::new(aws_lc_rs::default_provider());
    let config = match tls.mode {
        TlsMode::Off => return Ok(None),
        TlsMode::Files => {
            let (cert, key) = (Path::new(&tls.cert), Path::new(&tls.key));
            let config = build(&provider, read_chain(cert)?, read_key(key)?).map_err(|err| {
                format!(
                    "cannot use the certificate \"{}\" with the key \"{}\": {err}",
                    cert.display(),
                    key.display()
                )
            })?;
            trace::info!("HTTPS with the certificate \"{}\"", cert.display());
            config
        }
        TlsMode::SelfSigned => self_signed(&provider, Path::new(&tls.dir), &names(&tls.names)?)?,
    };
    Ok(Some(Arc::new(config)))
}

fn build(
    provider: &Arc<CryptoProvider>,
    chain: Vec<CertificateDer<'static>>,
    key: PrivateKeyDer<'static>,
) -> Result<ServerConfig, rustls::Error> {
    ServerConfig::builder_with_provider(Arc::clone(provider))
        .with_safe_default_protocol_versions()?
        .with_no_client_auth()
        .with_single_cert(chain, key)
}

fn read_chain(path: &Path) -> Result<Vec<CertificateDer<'static>>, BoxError> {
    let chain = CertificateDer::pem_file_iter(path)
        .and_then(|certs| certs.collect::<Result<Vec<_>, _>>())
        .map_err(|err| format!("cannot read the certificate \"{}\": {err}", path.display()))?;
    if chain.is_empty() {
        return Err(format!("no certificate in \"{}\"", path.display()).into());
    }
    Ok(chain)
}

fn read_key(path: &Path) -> Result<PrivateKeyDer<'static>, BoxError> {
    PrivateKeyDer::from_pem_file(path)
        .map_err(|err| format!("cannot read the private key \"{}\": {err}", path.display()).into())
}

// Nombres del certificado autofirmado: los locales y los configurados, en minúsculas y sin repetir.
fn names(configured: &[String]) -> Result<Vec<String>, BoxError> {
    let mut names = LOCAL_NAMES.map(str::to_owned).to_vec();
    for raw in configured {
        let name = raw.trim().to_ascii_lowercase();
        if ServerName::try_from(name.as_str()).is_err() {
            return Err(format!(
                "invalid name \"{raw}\" in names of [server.tls], expected a host name or an IP \
                 address"
            )
            .into());
        }
        if !names.contains(&name) {
            names.push(name);
        }
    }
    Ok(names)
}

// Reutiliza el certificado autofirmado de `dir` si sigue valiendo para `names`; si no, genera otro
// y lo guarda en su lugar.
fn self_signed(
    provider: &Arc<CryptoProvider>,
    dir: &Path,
    names: &[String],
) -> Result<ServerConfig, BoxError> {
    let cert_path = dir.join(SELF_SIGNED_CERT);
    let key_path = dir.join(SELF_SIGNED_KEY);
    if let (Ok(chain), Ok(key)) = (read_chain(&cert_path), read_key(&key_path))
        && is_current(provider, &chain[0], names)
        && let Ok(config) = build(provider, chain, key)
    {
        trace::info!(
            "HTTPS with the self-signed certificate \"{}\"",
            cert_path.display()
        );
        return Ok(config);
    }

    let (cert, key) =
        generate(names).map_err(|err| format!("cannot generate a certificate: {err}"))?;
    let save = || -> io::Result<()> {
        fs::create_dir_all(dir)?;
        write_private(&key_path, &key.serialize_pem())?;
        fs::write(&cert_path, cert.pem())
    };
    save().map_err(|err| {
        format!(
            "cannot save the self-signed certificate in \"{}\": {err}",
            dir.display()
        )
    })?;
    trace::info!(
        "HTTPS with a new self-signed certificate for {}: \"{}\" (browsers warn about it until it \
         is trusted on each device)",
        names.join(", "),
        cert_path.display()
    );
    let key = PrivatePkcs8KeyDer::from(key.serialize_der()).into();
    Ok(build(provider, vec![cert.der().clone()], key)?)
}

// Si un navegador que confiara en el certificado lo aceptaría para todos los nombres, ahora y
// dentro de `RENEW_DAYS` días: comprueba a la vez los nombres y la validez, sin leer los campos
// del certificado. Ahora también, porque uno generado con el reloj adelantado aún no valdría.
fn is_current(provider: &Arc<CryptoProvider>, cert: &CertificateDer<'_>, names: &[String]) -> bool {
    let mut roots = RootCertStore::empty();
    if roots.add(cert.clone()).is_err() {
        return false;
    }
    let Ok(verifier) =
        WebPkiServerVerifier::builder_with_provider(Arc::new(roots), Arc::clone(provider)).build()
    else {
        return false;
    };
    let now = UnixTime::now();
    let later =
        UnixTime::since_unix_epoch(Duration::from_secs(now.as_secs() + RENEW_DAYS * 86_400));
    names.iter().all(|name| {
        ServerName::try_from(name.as_str()).is_ok_and(|name| {
            [now, later].into_iter().all(|time| {
                verifier
                    .verify_server_cert(cert, &[], &name, &[], time)
                    .is_ok()
            })
        })
    })
}

// Genera un certificado autofirmado para `names`, con una clave ECDSA P-256, la más extendida.
fn generate(names: &[String]) -> Result<(rcgen::Certificate, rcgen::KeyPair), rcgen::Error> {
    let mut params = rcgen::CertificateParams::new(names.to_vec())?;
    // Empieza un día antes, por si el reloj de algún equipo va retrasado, y dura
    // `SELF_SIGNED_DAYS` en total.
    let ymd = |day: chrono::NaiveDate| {
        rcgen::date_time_ymd(day.year(), day.month() as u8, day.day() as u8)
    };
    let start = chrono::Utc::now().date_naive() - chrono::Days::new(1);
    params.not_before = ymd(start);
    params.not_after = ymd(start + chrono::Days::new(SELF_SIGNED_DAYS));
    params.distinguished_name = rcgen::DistinguishedName::new();
    params.distinguished_name.push(
        rcgen::DnType::CommonName,
        global::SETTINGS.app.name.as_str(),
    );
    params.key_usages = vec![rcgen::KeyUsagePurpose::DigitalSignature];
    params.extended_key_usages = vec![rcgen::ExtendedKeyUsagePurpose::ServerAuth];
    let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256)?;
    let cert = params.self_signed(&key)?;
    Ok((cert, key))
}

// Escribe la clave de modo que, en Unix, sólo pueda leerla su dueño. Borra antes la anterior,
// porque los permisos sólo se fijan al crear el archivo, y no sigue un enlace en su lugar.
fn write_private(path: &Path, contents: &str) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(err) if err.kind() != io::ErrorKind::NotFound => return Err(err),
        _ => {}
    }
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)?.write_all(contents.as_bytes())
}

// **< TlsListener >********************************************************************************

// Escucha de conexiones TLS para `axum::serve()`. Cada saludo TLS va en una tarea aparte y con
// tiempo máximo: hecho dentro de `accept()`, un cliente lento detendría la entrada de los demás.
pub(crate) struct TlsListener {
    tcp: TcpListener,
    acceptor: TlsAcceptor,
    handshakes: JoinSet<Option<(TlsStream<TcpStream>, SocketAddr)>>,
}

impl TlsListener {
    pub(crate) fn new(tcp: TcpListener, config: Arc<ServerConfig>) -> Self {
        Self {
            tcp,
            acceptor: TlsAcceptor::from(config),
            handshakes: JoinSet::new(),
        }
    }
}

impl axum::serve::Listener for TlsListener {
    type Io = TlsStream<TcpStream>;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        loop {
            tokio::select! {
                // El `accept()` de axum para `TcpListener` ya atiende los errores de la conexión.
                (stream, addr) = axum::serve::Listener::accept(&mut self.tcp) => {
                    let acceptor = self.acceptor.clone();
                    self.handshakes.spawn(async move {
                        match tokio::time::timeout(HANDSHAKE_TIMEOUT, acceptor.accept(stream)).await
                        {
                            Ok(Ok(stream)) => Some((stream, addr)),
                            Ok(Err(err)) => {
                                trace::debug!("TLS handshake with {addr} failed: {err}");
                                None
                            }
                            Err(_) => {
                                trace::debug!("TLS handshake with {addr} timed out");
                                None
                            }
                        }
                    });
                }
                // El patrón admite también los saludos fallidos, que se descartan dentro: si no
                // los admitiera, tras uno fallido esta rama quedaría desactivada hasta la siguiente
                // conexión, y los saludos ya terminados esperarían con ella.
                Some(done) = self.handshakes.join_next() => {
                    if let Ok(Some(connection)) = done {
                        return connection;
                    }
                }
            }
        }
    }

    fn local_addr(&self) -> io::Result<Self::Addr> {
        self.tcp.local_addr()
    }
}

// **< HSTS >***************************************************************************************

// Añade a todas las respuestas `Strict-Transport-Security` con `hsts_max_age_secs`, salvo que la
// respuesta ya la lleve. Sin ese ajuste, el router no cambia y no cuesta nada.
pub(crate) fn with_hsts(router: axum::Router, tls: &TlsSettings) -> axum::Router {
    match tls.hsts_max_age_secs {
        0 => router,
        secs => {
            let value = HeaderValue::try_from(format!("max-age={secs}"))
                .expect("max-age with ASCII digits is a valid header value");
            router.layer(SetResponseHeaderLayer::if_not_present(
                header::STRICT_TRANSPORT_SECURITY,
                value,
            ))
        }
    }
}

// **< Redirección a HTTPS >************************************************************************

// Atiende el puerto de `redirect_port`, que sólo redirige a HTTPS en `https_port`.
pub(crate) async fn serve_redirect(listener: TcpListener, https_port: u16) {
    let router = axum::Router::new().fallback(move |headers: HeaderMap, uri: Uri| async move {
        redirect_to_https(&headers, &uri, https_port)
    });
    if let Err(err) = axum::serve(listener, router).await {
        trace::error!("Redirection from HTTP to HTTPS stopped: {err}");
    }
}

// Redirige a la misma dirección por HTTPS, con `307` para que el navegador no la recuerde, como
// `UseHttpsRedirection()` de ASP.NET Core. Sin un `Host` válido no hay adónde redirigir.
fn redirect_to_https(headers: &HeaderMap, uri: &Uri, https_port: u16) -> Response {
    let location = headers
        .get(header::HOST)
        .and_then(|host| host.to_str().ok())
        .and_then(|host| host.parse::<Authority>().ok())
        .and_then(|host| https_location(host.host(), uri, https_port));
    match location {
        Some(location) => (
            StatusCode::TEMPORARY_REDIRECT,
            [(header::LOCATION, location)],
        )
            .into_response(),
        None => StatusCode::BAD_REQUEST.into_response(),
    }
}

fn https_location(host: &str, uri: &Uri, port: u16) -> Option<HeaderValue> {
    let path = uri.path_and_query().map_or("/", |path| path.as_str());
    let mut location = String::with_capacity(host.len() + path.len() + 14);
    location.push_str("https://");
    location.push_str(host);
    if port != 443 {
        location.push(':');
        location.push_str(&port.to_string());
    }
    location.push_str(path);
    HeaderValue::try_from(location).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::global::TlsSettings;

    use axum::extract::ConnectInfo;
    use axum::serve::ListenerExt;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio_rustls::TlsConnector;
    use tokio_rustls::rustls::ClientConfig;

    fn provider() -> Arc<CryptoProvider> {
        Arc::new(aws_lc_rs::default_provider())
    }

    fn self_signed_settings(dir: &Path, names: &[&str]) -> TlsSettings {
        TlsSettings {
            mode: TlsMode::SelfSigned,
            names: names.iter().map(|name| name.to_string()).collect(),
            dir: dir.to_string_lossy().into_owned(),
            ..Default::default()
        }
    }

    #[test]
    fn names_add_the_configured_ones_to_the_local_ones() {
        let names = names(&[
            " Inventory.Intranet ".into(),
            "localhost".into(),
            "10.0.0.5".into(),
        ]);
        assert_eq!(
            names.unwrap(),
            [
                "localhost",
                "127.0.0.1",
                "::1",
                "inventory.intranet",
                "10.0.0.5"
            ]
        );
        assert!(super::names(&["no spaces".into()]).is_err());
    }

    #[test]
    fn self_signed_certificate_is_reused_until_the_names_change() {
        let dir = tempfile::tempdir().unwrap();
        let cert_path = dir.path().join(SELF_SIGNED_CERT);
        let key_path = dir.path().join(SELF_SIGNED_KEY);

        // The first start generates it, the next ones reuse it.
        server_config(&self_signed_settings(dir.path(), &["app.intranet"])).unwrap();
        let first = fs::read(&cert_path).unwrap();
        server_config(&self_signed_settings(dir.path(), &["app.intranet"])).unwrap();
        assert_eq!(fs::read(&cert_path).unwrap(), first);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&key_path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }

        // A new name, a damaged key or a certificate about to expire replace it.
        server_config(&self_signed_settings(
            dir.path(),
            &["app.intranet", "10.0.0.5"],
        ))
        .unwrap();
        let second = fs::read(&cert_path).unwrap();
        assert_ne!(second, first);
        fs::write(&key_path, "not a key").unwrap();
        server_config(&self_signed_settings(
            dir.path(),
            &["app.intranet", "10.0.0.5"],
        ))
        .unwrap();
        assert_ne!(fs::read(&cert_path).unwrap(), second);
    }

    #[test]
    fn a_certificate_is_current_with_all_the_names_and_time_left() {
        let names = names(&["app.intranet".into()]).unwrap();
        let (cert, _) = generate(&names).unwrap();
        assert!(is_current(&provider(), cert.der(), &names));
        let mut more = names.clone();
        more.push("other.intranet".to_owned());
        assert!(!is_current(&provider(), cert.der(), &more));

        // Fewer days left than RENEW_DAYS.
        let mut params = rcgen::CertificateParams::new(names.clone()).unwrap();
        let soon = chrono::Utc::now().date_naive() + chrono::Days::new(RENEW_DAYS - 1);
        params.not_after = rcgen::date_time_ymd(soon.year(), soon.month() as u8, soon.day() as u8);
        let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).unwrap();
        let expiring = params.self_signed(&key).unwrap();
        assert!(!is_current(&provider(), expiring.der(), &names));

        // Not valid yet, as when it was generated with the clock ahead.
        let mut params = rcgen::CertificateParams::new(names.clone()).unwrap();
        let ahead = chrono::Utc::now().date_naive() + chrono::Days::new(5);
        params.not_before =
            rcgen::date_time_ymd(ahead.year(), ahead.month() as u8, ahead.day() as u8);
        let not_yet = params.self_signed(&key).unwrap();
        assert!(!is_current(&provider(), not_yet.der(), &names));
    }

    #[test]
    fn files_must_exist_and_match() {
        let dir = tempfile::tempdir().unwrap();
        let names = names(&[]).unwrap();
        let (cert, _) = generate(&names).unwrap();
        let (_, other_key) = generate(&names).unwrap();
        let cert_path = dir.path().join("cert.pem");
        let key_path = dir.path().join("key.pem");
        fs::write(&cert_path, cert.pem()).unwrap();
        fs::write(&key_path, other_key.serialize_pem()).unwrap();
        let files = TlsSettings {
            mode: TlsMode::Files,
            cert: cert_path.to_string_lossy().into_owned(),
            key: key_path.to_string_lossy().into_owned(),
            ..Default::default()
        };
        let err = server_config(&files).unwrap_err().to_string();
        assert!(err.starts_with("cannot use the certificate"), "{err}");

        let missing = TlsSettings {
            cert: dir
                .path()
                .join("missing.pem")
                .to_string_lossy()
                .into_owned(),
            ..files
        };
        let err = server_config(&missing).unwrap_err().to_string();
        assert!(err.starts_with("cannot read the certificate"), "{err}");
    }

    // A client that trusts the self-signed certificate of `dir` and asks for `/`.
    async fn get(addr: SocketAddr, dir: &Path, stream: Option<TcpStream>) -> String {
        let mut roots = RootCertStore::empty();
        roots
            .add(read_chain(&dir.join(SELF_SIGNED_CERT)).unwrap().remove(0))
            .unwrap();
        let config = ClientConfig::builder_with_provider(provider())
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_root_certificates(roots)
            .with_no_client_auth();
        let tcp = match stream {
            Some(stream) => stream,
            None => TcpStream::connect(addr).await.unwrap(),
        };
        let name = ServerName::try_from("localhost").unwrap();
        let mut tls = TlsConnector::from(Arc::new(config))
            .connect(name, tcp)
            .await
            .unwrap();
        tls.write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
            .await
            .unwrap();
        let mut response = String::new();
        tls.read_to_string(&mut response).await.unwrap();
        response
    }

    #[tokio::test]
    async fn slow_or_failed_handshakes_do_not_hold_back_the_others() {
        let dir = tempfile::tempdir().unwrap();
        let config = server_config(&self_signed_settings(dir.path(), &[]))
            .unwrap()
            .unwrap();
        let tcp = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = tcp.local_addr().unwrap();
        // The same wrapping as `Application::run()`, so `ConnectInfo` must be there.
        let router = axum::Router::new().route(
            "/",
            axum::routing::get(|ConnectInfo(peer): ConnectInfo<SocketAddr>| async move {
                peer.ip().to_string()
            }),
        );
        let listener = TlsListener::new(tcp, config).tap_io(|_| ());
        tokio::spawn(async move {
            axum::serve(
                listener,
                router.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .await
        });

        // A client that connects and says nothing.
        let _silent = TcpStream::connect(addr).await.unwrap();
        // A client that waits before its handshake...
        let waiting = TcpStream::connect(addr).await.unwrap();
        // ...while another one fails its own.
        let mut broken = TcpStream::connect(addr).await.unwrap();
        broken.write_all(b"GET / HTTP/1.1\r\n\r\n").await.unwrap();
        let mut rest = Vec::new();
        let _ = broken.read_to_end(&mut rest).await;

        let served =
            tokio::time::timeout(Duration::from_secs(5), get(addr, dir.path(), Some(waiting)));
        let response = served.await.expect("the waiting client was held back");
        assert!(response.starts_with("HTTP/1.1 200"), "{response}");
        assert!(response.ends_with("127.0.0.1"), "{response}");
    }

    #[tokio::test]
    async fn hsts_is_sent_in_every_response_only_when_asked() {
        use tower::ServiceExt;

        let router = || {
            axum::Router::new()
                .route("/", axum::routing::get(|| async { "home" }))
                .route(
                    "/own",
                    axum::routing::get(|| async {
                        ([(header::STRICT_TRANSPORT_SECURITY, "max-age=60")], "own")
                    }),
                )
        };
        let hsts = |tls: &TlsSettings, path: &'static str| {
            let router = with_hsts(router(), tls);
            async move {
                let request = axum::http::Request::get(path)
                    .body(axum::body::Body::empty())
                    .unwrap();
                let response = router.oneshot(request).await.unwrap();
                response
                    .headers()
                    .get(header::STRICT_TRANSPORT_SECURITY)
                    .map(|value| value.to_str().unwrap().to_owned())
            }
        };

        let asked = TlsSettings {
            mode: TlsMode::SelfSigned,
            hsts_max_age_secs: 300,
            ..Default::default()
        };
        assert_eq!(hsts(&asked, "/").await.as_deref(), Some("max-age=300"));
        // Also in the responses without a route, and the one a handler sets is kept.
        assert_eq!(
            hsts(&asked, "/missing").await.as_deref(),
            Some("max-age=300")
        );
        assert_eq!(hsts(&asked, "/own").await.as_deref(), Some("max-age=60"));
        assert_eq!(hsts(&TlsSettings::default(), "/").await, None);
    }

    #[test]
    fn http_is_redirected_to_the_same_address_with_https() {
        let uri = Uri::from_static("/items?page=2");
        let location = |host: &str, port| {
            let mut headers = HeaderMap::new();
            headers.insert(header::HOST, HeaderValue::from_str(host).unwrap());
            let response = redirect_to_https(&headers, &uri, port);
            assert_eq!(response.status(), StatusCode::TEMPORARY_REDIRECT);
            response.headers()[header::LOCATION]
                .to_str()
                .unwrap()
                .to_owned()
        };
        assert_eq!(
            location("app.intranet:8080", 8443),
            "https://app.intranet:8443/items?page=2"
        );
        assert_eq!(
            location("app.intranet", 443),
            "https://app.intranet/items?page=2"
        );
        assert_eq!(
            location("[::1]:8080", 8443),
            "https://[::1]:8443/items?page=2"
        );

        // Without a valid host there is nowhere to go.
        let response = redirect_to_https(&HeaderMap::new(), &uri, 443);
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let mut headers = HeaderMap::new();
        headers.insert(header::HOST, HeaderValue::from_static("bad host"));
        let response = redirect_to_https(&headers, &uri, 443);
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }
}

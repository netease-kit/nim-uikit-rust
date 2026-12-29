//! Loopback-only checks of the Electron user-center contract. The server
//! accepts synthetic values and cannot deliver a real text message.
use im_kit_rune_ui::sdk;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::time::Duration;

fn endpoint(
    method: &'static str,
    body: serde_json::Value,
    reply: &'static str,
) -> (String, std::thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}/", listener.local_addr().unwrap());
    let task = std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut input = BufReader::new(&socket);
        let mut request = String::new();
        input.read_line(&mut request).unwrap();
        assert!(request.starts_with(&format!("POST /userCenter/v1/auth/{method} ")));
        let mut headers = std::collections::HashMap::new();
        loop {
            let mut line = String::new();
            input.read_line(&mut line).unwrap();
            if line.trim().is_empty() {
                break;
            }
            let (name, value) = line.split_once(':').unwrap();
            headers.insert(name.to_ascii_lowercase(), value.trim().to_owned());
        }
        assert_eq!(headers["appkey"], "fixture");
        assert_eq!(headers["parentscope"], "2");
        assert_eq!(headers["scope"], "7");
        let mut bytes = vec![0; headers["content-length"].parse().unwrap()];
        input.read_exact(&mut bytes).unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&bytes).unwrap(),
            body
        );
        write!(socket,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",reply.len()).unwrap();
    });
    (base, task)
}

#[test]
fn sms_request_and_login_parse_the_electron_envelopes() {
    let phone = "13800000000";
    let (base, server) = endpoint(
        "sendLoginSmsCode",
        serde_json::json!({"mobile":phone}),
        r#"{"code":200,"data":{"isFirstRegister":false}}"#,
    );
    futures_executor::block_on(sdk::send_login_sms_code(
        "fixture".into(),
        base,
        phone.into(),
    ))
    .unwrap();
    server.join().unwrap();
    for (reply, ok) in [
        (
            r#"{"code":200,"data":{"imAccid":"fixture-user","imToken":"test-only"}}"#,
            true,
        ),
        (
            r#"{"code":200,"data":{"imAccid":"fixture-user","imToken":""}}"#,
            false,
        ),
        (r#"{"code":400,"errMsg":"invalid code"}"#, false),
    ] {
        let (base, server) = endpoint(
            "loginRegisterByCode",
            serde_json::json!({"mobile":phone,"smsCode":"012345"}),
            reply,
        );
        let result = futures_executor::block_on(sdk::login_register_by_sms_code(
            "fixture".into(),
            base,
            phone.into(),
            "012345".into(),
        ));
        server.join().unwrap();
        assert_eq!(result.is_ok(), ok);
        if let Ok(data) = result {
            assert_eq!(data.account, "fixture-user");
            assert!(!data.token.is_empty());
        }
    }
}

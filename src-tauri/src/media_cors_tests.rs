//! Native speech-audio CORS security contract, scoped to the *installed* Windows
//! WebView2 origin observed in the owner-host acceptance receipt.
//! No mock protocol server, no user recordings, no test-only IPC.
use super::*;
use speech_core::{model::{ScriptInput, ScriptLineInput}, service::Mutation};
use std::{fs, io::{Seek, SeekFrom, Write}, path::PathBuf};

const URL: &str = "http://speech-audio.localhost/11111111-2222-4333-8444-555555555555";
const APP: &str = "http://tauri.localhost";

fn req(method: &str, uri: &str, headers: &[(&str, &str)]) -> Request<Vec<u8>> {
    let mut builder = Request::builder().method(method).uri(uri);
    for &(name, value) in headers {
        let name = tauri::http::header::HeaderName::from_bytes(name.as_bytes()).unwrap();
        let value = tauri::http::header::HeaderValue::from_str(value).unwrap();
        builder = builder.header(name, value);
    }
    builder.body(Vec::new()).unwrap()
}

fn header<'a>(resp: &'a Response<Vec<u8>>, name: &str) -> Option<&'a str> {
    resp.headers().get(name).map(|value| value.to_str().unwrap())
}

fn preflight_request(origin: &str, method: &str, fields: &str) -> Request<Vec<u8>> {
    req("OPTIONS", URL, &[
        ("Origin", origin),
        ("Access-Control-Request-Method", method),
        ("Access-Control-Request-Headers", fields),
    ])
}

#[test]
fn cors_policy_acceptance_preflight_allows_only_expected_origin_and_headers() {
    let session = Session::new(); // No project required for syntactic preflight.
    for method in ["GET", "HEAD"] {
        for fields in ["range", "if-range", "range, if-range", "If-Range, Range"] {
            let response = response(&session, &preflight_request(APP, method, fields));
            assert_eq!(response.status(), StatusCode::NO_CONTENT, "{method}: {fields}");
            assert!(response.body().is_empty());
            assert_eq!(header(&response, "Content-Length"), Some("0"));
            assert_eq!(header(&response, "Cache-Control"), Some("no-store"));
            assert_eq!(header(&response, "Access-Control-Allow-Origin"), Some(APP));
            assert_eq!(header(&response, "Access-Control-Allow-Methods"), Some("GET, HEAD"));
            assert_eq!(header(&response, "Access-Control-Allow-Headers"), Some("Range, If-Range"));
            assert_eq!(
                header(&response, "Vary"),
                Some("Origin, Access-Control-Request-Method, Access-Control-Request-Headers"),
            );
            assert!(header(&response, "Access-Control-Allow-Credentials").is_none());
        }
    }
    let no_custom_fields = req("OPTIONS", URL, &[
        ("Origin", APP), ("Access-Control-Request-Method", "GET"),
    ]);
    assert_eq!(response(&session, &no_custom_fields).status(), StatusCode::NO_CONTENT);
}

#[test]
fn cors_policy_acceptance_preflight_fails_closed_for_untrusted_inputs() {
    let session = Session::new();
    for origin in [
        "null", "https://tauri.localhost", "http://tauri.localhost:1420",
        "http://tauri.localhost.evil.example", "http://127.0.0.1:1420",
        "https://example.invalid",
    ] {
        let response = response(&session, &preflight_request(origin, "GET", "range"));
        assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED, "{origin}");
        assert_eq!(header(&response, "Access-Control-Allow-Origin"), None);
        assert_eq!(header(&response, "Access-Control-Allow-Methods"), None);
        assert_eq!(header(&response, "Allow"), Some("GET, HEAD"));
        assert!(response.body().is_empty());
    }
    let absent = req("OPTIONS", URL, &[("Access-Control-Request-Method", "GET")]);
    assert_eq!(response(&session, &absent).status(), StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(header(&response(&session, &absent), "Access-Control-Allow-Origin"), None);

    let duplicate = req("OPTIONS", URL, &[
        ("Origin", APP), ("Origin", APP), ("Access-Control-Request-Method", "GET"),
    ]);
    assert_eq!(header(&response(&session, &duplicate), "Access-Control-Allow-Origin"), None);

    for method in ["POST", "DELETE", "TRACE", "get", ""] {
        let response = response(&session, &preflight_request(APP, method, "range"));
        assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED, "{method:?}");
        assert!(header(&response, "Access-Control-Allow-Methods").is_none());
        assert!(response.body().is_empty());
    }
    for fields in [
        "authorization", "cookie", "x-secret", "range, authorization",
        "if-range, content-type", "range, range", "if-range, if-range", ",range",
    ] {
        let response = response(&session, &preflight_request(APP, "GET", fields));
        assert_eq!(response.status(), StatusCode::FORBIDDEN, "{fields}");
        assert!(header(&response, "Access-Control-Allow-Headers").is_none());
        assert!(response.body().is_empty());
    }
    let no_method = req("OPTIONS", URL, &[("Origin", APP)]);
    assert_eq!(response(&session, &no_method).status(), StatusCode::METHOD_NOT_ALLOWED);
    let bad_path = req("OPTIONS", "http://speech-audio.localhost/not-a-uuid", &[
        ("Origin", APP), ("Access-Control-Request-Method", "GET"),
    ]);
    assert_eq!(response(&session, &bad_path).status(), StatusCode::BAD_REQUEST);
    let bad_query = req("OPTIONS", &format!("{URL}?untrusted=1"), &[
        ("Origin", APP), ("Access-Control-Request-Method", "GET"),
    ]);
    assert_eq!(response(&session, &bad_query).status(), StatusCode::BAD_REQUEST);
}

struct OwnedProject(PathBuf);
impl Drop for OwnedProject {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

fn recorded_wav() -> (OwnedProject, Session, String, Vec<u8>) {
    let root = std::env::temp_dir().join(format!(
        "speech-cors-contract-{}-{}", std::process::id(), speech_core::util::id()
    ));
    fs::create_dir(&root).unwrap();
    let owned = OwnedProject(root.clone());
    let frames: u32 = 1_200_000;
    let bytes = frames * 2;
    let mut wav = Vec::with_capacity((44 + bytes) as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(bytes + 36).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&48_000u32.to_le_bytes());
    wav.extend_from_slice(&96_000u32.to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&bytes.to_le_bytes());
    for i in 0..frames {
        let sample = if i % 2 == 0 { 8192i16 } else { -8192i16 };
        wav.extend_from_slice(&sample.to_le_bytes());
    }
    assert_eq!(wav.len(), 2_400_044);
    let source = root.join("input.wav");
    fs::write(&source, &wav).unwrap();
    let session = Session::new();
    let state = session.create(&root.join("project"), "CORS fixture", "en-US").unwrap();
    let state = session.apply(Mutation::AddLines {
        expected_revision: state.project.revision,
        script: ScriptInput {
            schema_version: "speech-script/0.1".into(),
            lines: vec![ScriptLineInput {
                speaker: "Narrator".into(), text: "Non-speech synthetic audio.".into(),
                scene: "Transport test".into(), language: "en-US".into(), source: None,
            }],
        },
    }).unwrap();
    let take = session.import_take(
        state.project.revision, &state.lines[0].id, &source, "Deterministic PCM fixture."
    ).unwrap();
    (owned, session, take.id, wav)
}

#[test]
fn cors_policy_acceptance_real_wav_get_head_range_and_failures() {
    let (_owned, session, id, wav) = recorded_wav();
    let uri = format!("http://speech-audio.localhost/{id}");

    let ordinary_audio = response(&session, &req("GET", &uri, &[]));
    assert_eq!(ordinary_audio.status(), StatusCode::OK);
    assert_eq!(ordinary_audio.body(), &wav);
    assert_eq!(header(&ordinary_audio, "Access-Control-Allow-Origin"), None);
    assert_eq!(header(&ordinary_audio, "Vary"), Some("Origin"));

    let full = response(&session, &req("GET", &uri, &[("Origin", APP)]));
    assert_eq!(full.status(), StatusCode::OK);
    assert_eq!(full.body(), &wav);
    assert_eq!(header(&full, "Access-Control-Allow-Origin"), Some(APP));
    assert_eq!(header(&full, "Access-Control-Expose-Headers"), Some("Content-Range, Accept-Ranges"));
    assert_eq!(header(&full, "Vary"), Some("Origin"));
    assert_eq!(header(&full, "Content-Length"), Some("2400044"));
    assert!(header(&full, "Access-Control-Allow-Credentials").is_none());

    let head = response(&session, &req("HEAD", &uri, &[("Origin", APP)]));
    assert_eq!(head.status(), StatusCode::OK);
    assert!(head.body().is_empty());
    assert_eq!(header(&head, "Content-Length"), Some("2400044"));
    assert_eq!(header(&head, "Access-Control-Allow-Origin"), Some(APP));

    let range = response(&session, &req("GET", &uri, &[
        ("Origin", APP), ("Range", "bytes=12-31")
    ]));
    assert_eq!(range.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(range.body(), &wav[12..32]);
    assert_eq!(header(&range, "Content-Range"), Some("bytes 12-31/2400044"));
    assert_eq!(header(&range, "Access-Control-Allow-Origin"), Some(APP));

    let suffix = response(&session, &req("GET", &uri, &[
        ("Origin", APP), ("Range", "bytes=-128")
    ]));
    assert_eq!(suffix.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(suffix.body(), &wav[wav.len()-128..]);
    assert_eq!(header(&suffix, "Access-Control-Allow-Origin"), Some(APP));

    let bad_range = response(&session, &req("GET", &uri, &[
        ("Origin", APP), ("Range", "bytes=9000000-")
    ]));
    assert_eq!(bad_range.status(), StatusCode::RANGE_NOT_SATISFIABLE);
    assert!(bad_range.body().is_empty());
    assert_eq!(header(&bad_range, "Content-Range"), Some("bytes */2400044"));
    assert_eq!(header(&bad_range, "Access-Control-Allow-Origin"), Some(APP));

    let denied = response(&session, &req("POST", &uri, &[("Origin", APP)]));
    assert_eq!(denied.status(), StatusCode::METHOD_NOT_ALLOWED);
    assert!(denied.body().is_empty());
    assert_eq!(header(&denied, "Allow"), Some("GET, HEAD"));
    assert_eq!(header(&denied, "Access-Control-Allow-Origin"), Some(APP));

    let invalid = response(&session, &req("GET", "http://speech-audio.localhost/not-a-uuid", &[
        ("Origin", APP)
    ]));
    assert_eq!(invalid.status(), StatusCode::BAD_REQUEST);
    assert!(invalid.body().is_empty());
    assert_eq!(header(&invalid, "Access-Control-Allow-Origin"), Some(APP));

    for origin in ["null", "https://example.invalid", "http://tauri.localhost:1420"] {
        let untrusted = response(&session, &req("GET", &uri, &[("Origin", origin)]));
        assert_eq!(header(&untrusted, "Access-Control-Allow-Origin"), None);
    }

    // A changed retained file must still produce only a zero-body error.
    let path = session.audio_path(&id).unwrap();
    let mut media = fs::OpenOptions::new().write(true).open(path).unwrap();
    media.seek(SeekFrom::Start(46)).unwrap();
    media.write_all(&[0x7f]).unwrap();
    media.sync_all().unwrap();
    drop(media);
    let corrupt = response(&session, &req("GET", &uri, &[("Origin", APP)]));
    assert_eq!(corrupt.status(), StatusCode::BAD_REQUEST);
    assert!(corrupt.body().is_empty());
    assert_eq!(header(&corrupt, "Access-Control-Allow-Origin"), Some(APP));
}

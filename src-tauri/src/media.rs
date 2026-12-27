//! App-scoped audio transport; no arbitrary file URLs or unsolicited partial data.
use speech_core::{error::{error,require,Result},media_range,util,Session};
use std::io::{Read,Seek,SeekFrom};
use tauri::http::{Request,Response,StatusCode};

fn empty(status:StatusCode)->Response<Vec<u8>> {
    let mut out=Response::new(Vec::new());*out.status_mut()=status;
    out.headers_mut().insert("Cache-Control","no-store".parse().expect("constant header"));
    out.headers_mut().insert("Content-Length","0".parse().expect("constant header"));
    out
}

// CORS is a script-read permission, not authorization to read arbitrary projects.
// Keep session-scoped media identity/integrity validation in response() unchanged.
const PACKAGED_WINDOWS_ORIGIN: &str = "http://tauri.localhost";

fn is_packaged_origin(request: &Request<Vec<u8>>) -> bool {
    cfg!(windows)
        && request.headers().get_all("origin").iter().count() == 1
        && request.headers().get("origin").and_then(|v| v.to_str().ok())
            == Some(PACKAGED_WINDOWS_ORIGIN)
}

fn with_cors(request: &Request<Vec<u8>>, mut out: Response<Vec<u8>>) -> Response<Vec<u8>> {
    // The plain <audio> element also works without Origin; never emit a wildcard
    // or reflect a caller-supplied value.
    out.headers_mut().insert("Vary", "Origin".parse().expect("constant header"));
    if is_packaged_origin(request) {
        out.headers_mut().insert(
            "Access-Control-Allow-Origin",
            PACKAGED_WINDOWS_ORIGIN.parse().expect("constant origin"),
        );
        out.headers_mut().insert(
            "Access-Control-Expose-Headers",
            "Content-Range, Accept-Ranges".parse().expect("constant header"),
        );
    }
    out
}

fn method_denied() -> Response<Vec<u8>> {
    let mut out = empty(StatusCode::METHOD_NOT_ALLOWED);
    out.headers_mut().insert("Allow", "GET, HEAD".parse().expect("constant header"));
    out
}

fn permitted_preflight_headers(request: &Request<Vec<u8>>) -> bool {
    let header_values = request.headers().get_all("access-control-request-headers");
    let mut values = header_values.iter();
    let Some(value) = values.next() else { return true; };
    if values.next().is_some() { return false; }
    let Ok(names) = value.to_str() else { return false; };
    let mut range = false;
    let mut if_range = false;
    for name in names.split(',') {
        let name = name.trim();
        if name.eq_ignore_ascii_case("range") && !range {
            range = true;
        } else if name.eq_ignore_ascii_case("if-range") && !if_range {
            if_range = true;
        } else {
            return false;
        }
    }
    true
}

fn preflight(request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    if !is_packaged_origin(request) {
        return with_cors(request, method_denied());
    }

    // Validate the structural media URL without opening any project or WAV.
    let take = request.uri().path().strip_prefix('/').unwrap_or("");
    if request.uri().query().is_some() || !util::valid_id(take) {
        return with_cors(request, empty(StatusCode::BAD_REQUEST));
    }

    let requested_methods = request.headers().get_all("access-control-request-method");
    let mut requested = requested_methods.iter();
    let allowed_method = requested.next()
        .and_then(|value| value.to_str().ok())
        .is_some_and(|method| method == "GET" || method == "HEAD")
        && requested.next().is_none();
    if !allowed_method {
        return with_cors(request, method_denied());
    }
    if !permitted_preflight_headers(request) {
        return with_cors(request, empty(StatusCode::FORBIDDEN));
    }

    let mut out = with_cors(request, empty(StatusCode::NO_CONTENT));
    out.headers_mut().insert(
        "Vary",
        "Origin, Access-Control-Request-Method, Access-Control-Request-Headers"
            .parse().expect("constant header"),
    );
    out.headers_mut().insert(
        "Access-Control-Allow-Methods", "GET, HEAD".parse().expect("constant header"),
    );
    out.headers_mut().insert(
        "Access-Control-Allow-Headers", "Range, If-Range".parse().expect("constant header"),
    );
    out
}

pub fn response(session:&Session,request:&Request<Vec<u8>>)->Response<Vec<u8>> {
    if request.method()=="OPTIONS" {return preflight(request);}
    if request.method()!="GET"&&request.method()!="HEAD" {
        return with_cors(request,method_denied());
    }
    let result=(||->Result<Response<Vec<u8>>>{
        require(request.uri().query().is_none(),"PATH_REJECTED","Unexpected media query.")?;
        let take=request.uri().path().strip_prefix('/').unwrap_or("");
        require(util::valid_id(take),"INVALID_INPUT","Invalid take ID.")?;
        let path=session.audio_path(take)?;
        let mut measured=speech_core::audio::inspect(&path)?;
        let snapshot=session.snapshot()?;
        let recorded=snapshot.takes.iter().find(|t|t.id==take).ok_or_else(||error("NOT_FOUND","Take not found."))?;
        measured.relative_path=recorded.audio.relative_path.clone();
        require(measured==recorded.audio,"MEDIA_CORRUPT","Audio differs from its recorded metadata.")?;
        // No validators are advertised. An If-Range request is answered with the
        // full current representation rather than pretending its validator matched.
        let range=if request.headers().contains_key("if-range"){None}else{request.headers().get("range").and_then(|r|r.to_str().ok())};
        let Some(span)=media_range::select(request.method().as_str(),range,measured.bytes) else {
            let mut out=empty(StatusCode::RANGE_NOT_SATISFIABLE);
            out.headers_mut().insert("Content-Range",format!("bytes */{}",measured.bytes).parse().map_err(|_|error("INVALID_INPUT","Invalid media range."))?);
            return Ok(out);
        };
        let mut body=Vec::new();
        if request.method()=="GET" {
            // WAV inspection bounds the whole file. Large no-Range GETs must return
            // the complete file with 200, not an unsolicited 2 MiB/206 response.
            let mut file=std::fs::File::open(&path)?;file.seek(SeekFrom::Start(span.start))?;
            file.take(span.length).read_to_end(&mut body)?;
            require(body.len() as u64==span.length&&util::hash_file(&path,speech_core::audio::MAX_AUDIO_BYTES)?.0==measured.sha256,"MEDIA_CORRUPT","Audio changed during playback access.")?;
        }
        let mut out=Response::builder().status(if span.partial{StatusCode::PARTIAL_CONTENT}else{StatusCode::OK})
            .header("Content-Type","audio/wav").header("Accept-Ranges","bytes")
            .header("Content-Length",span.length.to_string()).header("Cache-Control","no-store")
            .header("X-Content-Type-Options","nosniff");
        if span.partial {out=out.header("Content-Range",format!("bytes {}-{}/{}",span.start,span.start+span.length-1,measured.bytes));}
        out.body(body).map_err(|_|error("HOST_TASK_FAILED","Unable to construct the audio response."))
    })();
    with_cors(request,result.unwrap_or_else(|_|empty(StatusCode::BAD_REQUEST)))
}

#[cfg(all(test, windows))]
#[path = "media_cors_tests.rs"]
mod cors_policy_acceptance;

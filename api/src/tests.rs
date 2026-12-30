//! API tests. Each test gets a fresh, migrated database via `#[sqlx::test]` (requires
//! DATABASE_URL at test time and a CREATEDB user). Fixtures are seeded programmatically —
//! CSV seeds are NOT a test fixture source.

use crate::app::{build_app, AppState};
use crate::util::{document_name, fmt_date, school_year_yy};
use argon2::{
    password_hash::{rand_core::OsRng, PasswordHasher, SaltString},
    Argon2,
};
use axum::body::{to_bytes, Body};
use axum::http::{HeaderMap, HeaderValue, Request, StatusCode};
use axum::Router;
use axum_extra::extract::cookie::Key;
use chrono::Utc;
use serde_json::{json, Value};
use sqlx::postgres::PgPool;
use tower::ServiceExt;

const TEST_PASSWORD: &str = "secret";

/// Fixed fixture set: one pos (mo/76), two rounds, one category, two prc rows
/// (one deadline round with an end date), one submission-info row, one app user
/// (granted the administrator role, ADR-004).
async fn seed(pool: &PgPool) {
    // ADR-001: compile-time-checked macros (offline cache in api/.sqlx).
    sqlx::query!("insert into round (code, human_code, name) values ('dk','DK','domáce kolo'), ('sk','SK','školské kolo')")
        .execute(pool)
        .await
        .unwrap();
    sqlx::query!("insert into competition_document_part (code, name) values ('','žiadna časť'), ('tr','teória')")
        .execute(pool)
        .await
        .unwrap();
    sqlx::query!("insert into competition_document_type (code, name) values ('ul','úlohy'), ('ri','riešenia')")
        .execute(pool)
        .await
        .unwrap();
    sqlx::query!("insert into pos (code, human_code, name, abbrev, volume, activity_code) values ('mo','MO','Matematická olympiáda','M',76,null)")
        .execute(pool)
        .await
        .unwrap();
    sqlx::query!("insert into pos_category (pos_code, category_code, category_code_document) values ('mo','A','A')")
        .execute(pool)
        .await
        .unwrap();
    sqlx::query!(
        "insert into pos_round_category (pos_code, round_code, category_code, starts_on, ends_on, is_do, has_mtz) values \
         ('mo','dk','A','2026-12-01'::date,null,false,false), \
         ('mo','sk','A','2026-12-08'::date,'2026-12-09'::date,true,false)"
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        "insert into round_category_submission_info (pos_code, round_code, category_code, received_on, updated_on, distributed_on) values \
         ('mo','dk','A','2026-11-20'::date,'2026-11-20 10:30:00'::timestamp,null)"
    )
    .execute(pool)
    .await
    .unwrap();
    let salt = SaltString::generate(&mut OsRng);
    let hash = Argon2::default()
        .hash_password(TEST_PASSWORD.as_bytes(), &salt)
        .unwrap()
        .to_string();
    let admin_id = sqlx::query_scalar!(
        "insert into app_user (username, password_hash, state, type) values ('admin', $1, 'active', 'admin') returning id",
        hash
    )
    .fetch_one(pool)
    .await
    .unwrap();
    // the fixture user is the administrator (ADR-004)
    sqlx::query!(
        "insert into app_user_role (user_id, role_code, pos_code) values ($1, 'administrator', '')",
        admin_id
    )
    .execute(pool)
    .await
    .unwrap();
}

/// Build the real router in-process with an isolated DOCUMENT_DIR and a test cookie key.
fn test_app(pool: PgPool) -> (Router, tempfile::TempDir) {
    test_app_with_cors(pool, Vec::new())
}

fn test_app_with_cors(pool: PgPool, cors_origins: Vec<HeaderValue>) -> (Router, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let state = AppState {
        pool,
        document_dir: dir.path().to_path_buf(),
        cookie_key: Key::from(&[7u8; 64]),
        cors_origins,
    };
    (build_app(state), dir)
}

fn get(uri: &str) -> Request<Body> {
    Request::builder().uri(uri).body(Body::empty()).unwrap()
}

fn get_cookie(uri: &str, cookie: &str) -> Request<Body> {
    let mut r = get(uri);
    r.headers_mut().insert("cookie", cookie.parse().unwrap());
    r
}

fn post_json(uri: &str, body: Value, cookie: Option<&str>) -> Request<Body> {
    let mut b = Request::builder()
        .method("POST")
        .uri(uri)
        .header("content-type", "application/json");
    if let Some(c) = cookie {
        b = b.header("cookie", c);
    }
    b.body(Body::from(body.to_string())).unwrap()
}

async fn call(app: &Router, req: Request<Body>) -> (StatusCode, HeaderMap, Value) {
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let headers = res.headers().clone();
    let bytes = to_bytes(res.into_body(), usize::MAX).await.unwrap();
    let json = if bytes.is_empty() {
        Value::Null
    } else {
        // error responses are JSON {"code","message"} (ADR-003); non-JSON fallback stays
        serde_json::from_slice(&bytes)
            .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into_owned()))
    };
    (status, headers, json)
}

/// Log in as the fixture admin user; returns the `nivam_session=...` cookie pair.
async fn login_cookie(app: &Router) -> String {
    login_cookie_as(app, "admin").await
}

/// Log in as the given user (password = TEST_PASSWORD); returns the cookie pair.
async fn login_cookie_as(app: &Router, username: &str) -> String {
    let (status, headers, _) = call(
        app,
        post_json(
            "/api/login",
            json!({"username": username, "password_hash": TEST_PASSWORD}),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    headers
        .get("set-cookie")
        .unwrap()
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string()
}

/// Insert an active user with TEST_PASSWORD and return its id.
async fn add_user(pool: &PgPool, username: &str) -> i32 {
    let salt = SaltString::generate(&mut OsRng);
    let hash = Argon2::default()
        .hash_password(TEST_PASSWORD.as_bytes(), &salt)
        .unwrap()
        .to_string();
    sqlx::query_scalar!(
        "insert into app_user (username, password_hash, state) values ($1, $2, 'active') returning id",
        username,
        hash
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

/// Grant a role row (pos_code '' = global scope, ADR-004).
async fn grant_role(pool: &PgPool, user_id: i32, role_code: &str, pos_code: &str) {
    sqlx::query!(
        "insert into app_user_role (user_id, role_code, pos_code) values ($1, $2, $3)",
        user_id,
        role_code,
        pos_code
    )
    .execute(pool)
    .await
    .unwrap();
}

/// Add one category to an author_leader assignment (explicit list, ADR-004).
async fn grant_category(pool: &PgPool, user_id: i32, pos_code: &str, category_code: &str) {
    sqlx::query!(
        "insert into app_user_role_category (user_id, role_code, pos_code, category_code) \
         values ($1, 'author_leader', $2, $3)",
        user_id,
        pos_code,
        category_code
    )
    .execute(pool)
    .await
    .unwrap();
}

fn put_json(uri: &str, body: Value, cookie: Option<&str>) -> Request<Body> {
    let mut b = Request::builder()
        .method("PUT")
        .uri(uri)
        .header("content-type", "application/json");
    if let Some(c) = cookie {
        b = b.header("cookie", c);
    }
    b.body(Body::from(body.to_string())).unwrap()
}

fn delete_json(uri: &str, body: Value, cookie: Option<&str>) -> Request<Body> {
    let mut b = Request::builder()
        .method("DELETE")
        .uri(uri)
        .header("content-type", "application/json");
    if let Some(c) = cookie {
        b = b.header("cookie", c);
    }
    b.body(Body::from(body.to_string())).unwrap()
}

fn multipart_submit(
    metadata: &str,
    file_name: &str,
    file_bytes: &[u8],
    cookie: &str,
) -> Request<Body> {
    multipart_submit_uri(
        "/api/document/mo/dk/A/submit",
        metadata,
        file_name,
        file_bytes,
        cookie,
    )
}

fn multipart_submit_uri(
    uri: &str,
    metadata: &str,
    file_name: &str,
    file_bytes: &[u8],
    cookie: &str,
) -> Request<Body> {
    let boundary = "TESTBOUNDARY";
    let mut body = Vec::new();
    body.extend_from_slice(
        format!("--{boundary}\r\nContent-Disposition: form-data; name=\"metadata\"\r\n\r\n{metadata}\r\n").as_bytes(),
    );
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"files\"; filename=\"{file_name}\"\r\nContent-Type: application/pdf\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(file_bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    Request::builder()
        .uri(uri)
        .method("POST")
        .header(
            "content-type",
            format!("multipart/form-data; boundary={boundary}"),
        )
        .header("cookie", cookie)
        .body(Body::from(body))
        .unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn health_ok(pool: PgPool) {
    let (app, _dir) = test_app(pool);
    let (status, _, json) = call(&app, get("/api/health")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["status"], "ok");
    assert_eq!(json["version"], env!("CARGO_PKG_VERSION"));
    let git = json["git"].as_str().unwrap();
    let built = json["built"].as_str().unwrap();
    assert!(!git.is_empty());
    assert_eq!(built.len(), 12);
    assert!(built.chars().all(|c| c.is_ascii_digit()));
    assert_eq!(json["build"], format!("{git}-{built}"));
}

#[sqlx::test(migrations = "./migrations")]
async fn terminovnik_shape(pool: PgPool) {
    seed(&pool).await;
    let (app, _dir) = test_app(pool);
    let (status, _, json) = call(&app, get("/api/terminovnik")).await;
    assert_eq!(status, StatusCode::OK);
    let groups = json["groups"].as_array().unwrap();
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0]["pos_code"], "mo");
    let cats = groups[0]["categories"].as_array().unwrap();
    assert_eq!(cats.len(), 1);
    assert_eq!(cats[0]["category_code"], "A");
    let cells = cats[0]["cells"].as_array().unwrap();
    assert_eq!(cells.len(), 2);
    let dk = cells.iter().find(|c| c["round_code"] == "dk").unwrap();
    assert_eq!(dk["text"], "1.12.2026");
    assert_eq!(dk["href"], "/podklady/mo/dk/A");
    assert_eq!(dk["received_on"], "20.11.2026");
    assert_eq!(dk["distributed_on"], Value::Null);
    let sk = cells.iter().find(|c| c["round_code"] == "sk").unwrap();
    assert_eq!(sk["text"], "do 8.12.2026/9.12.2026");
    assert_eq!(sk["received_on"], Value::Null);
}

#[sqlx::test(migrations = "./migrations")]
async fn podklady_detail_and_404(pool: PgPool) {
    seed(&pool).await;
    let (app, _dir) = test_app(pool);
    let (status, _, json) = call(&app, get("/api/podklady/mo/dk/A")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["title"], "Matematická olympiáda – 76. ročník");
    assert_eq!(json["round_label"], "Domáce kolo");
    assert_eq!(json["category_code"], "A");
    assert_eq!(json["termin"], "1.12.2026");
    let (status, _, json) = call(&app, get("/api/podklady/xx/dk/A")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(json["code"], "not_found");
    assert!(json["message"].is_string());
}

#[sqlx::test(migrations = "./migrations")]
async fn enum_lookup(pool: PgPool) {
    seed(&pool).await;
    let (app, _dir) = test_app(pool);
    let (status, _, json) = call(&app, get("/api/enum/round")).await;
    assert_eq!(status, StatusCode::OK);
    let rows = json.as_array().unwrap();
    assert!(rows.iter().any(|r| r["code"] == "dk"));
    let (status, _, json) = call(&app, get("/api/enum/bogus")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(json["code"], "not_found");
}

#[sqlx::test(migrations = "./migrations")]
async fn document_list_empty_and_404(pool: PgPool) {
    seed(&pool).await;
    let (app, _dir) = test_app(pool);
    let (status, _, json) = call(&app, get("/api/document/mo/dk/A")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json.as_array().unwrap().len(), 0);
    let (status, _, json) = call(&app, get("/api/document/mo/xx/A")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(json["code"], "not_found");
}

#[sqlx::test(migrations = "./migrations")]
async fn auth_flow(pool: PgPool) {
    seed(&pool).await;
    let (app, _dir) = test_app(pool);
    // protected route without cookie -> 401
    let (status, _, json) = call(&app, get("/api/me")).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(json["code"], "unauthorized");
    // wrong password -> 401
    let (status, _, json) = call(
        &app,
        post_json(
            "/api/login",
            json!({"username": "admin", "password_hash": "wrong"}),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(json["code"], "unauthorized");
    // submit without cookie -> 401
    let (status, _, json) = call(
        &app,
        multipart_submit("[]", "x.pdf", b"x", "nivam_session=bad"),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(json["code"], "unauthorized");
    // malformed JSON body -> 400 bad_request (ApiJson rejection, ADR-003)
    let (status, _, json) = call(
        &app,
        Request::builder()
            .method("POST")
            .uri("/api/login")
            .header("content-type", "application/json")
            .body(Body::from("{not json"))
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(json["code"], "bad_request");
    // good login -> 200 + cookie; me with cookie -> 200
    let cookie = login_cookie(&app).await;
    assert!(cookie.starts_with("nivam_session="));
    let (status, _, json) = call(&app, {
        let mut r = get("/api/me");
        r.headers_mut().insert("cookie", cookie.parse().unwrap());
        r
    })
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["username"], "admin");
    // /api/me now also carries the user type and role assignments (client admin route guard)
    assert_eq!(json["type"], "admin");
    assert_eq!(
        json["roles"],
        json!([{ "role": "administrator", "pos_code": "", "categories": [] }])
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn document_submit_list_delete(pool: PgPool) {
    seed(&pool).await;
    let (app, dir) = test_app(pool);
    let cookie = login_cookie(&app).await;

    let metadata = r#"[{"file_index":0,"document_part":"","document_type":"ul","document_ext":"pdf","is_hungarian":false}]"#;
    let (status, _, json) = call(
        &app,
        multipart_submit(metadata, "tasks.pdf", b"%PDF-1", &cookie),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED); // submit returns 201 (ADR-003)
    let expected_name = document_name(
        "M",
        76,
        "dk",
        "A",
        None,
        "ul",
        &school_year_yy(),
        false,
        "pdf",
    );
    assert_eq!(json["saved"], json!([expected_name]));
    // file written under DOCUMENT_DIR/mo/dk/A/
    let written = std::fs::read(dir.path().join("mo/dk/A").join(&expected_name)).unwrap();
    assert_eq!(written, b"%PDF-1");
    // list shows the row
    let (status, _, json) = call(&app, get("/api/document/mo/dk/A")).await;
    assert_eq!(status, StatusCode::OK);
    let rows = json.as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["original_name"], "tasks.pdf");
    assert_eq!(rows[0]["document_type"], "ul");
    // submission info: row already existed (seeded) -> submit only bumps updated_on,
    // received_on keeps the seeded value (current behavior)
    let (status, _, json) = call(&app, get("/api/round-info/mo/dk/A")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["received_on"], "20.11.2026");
    // insert branch: submitting to sk (no info row yet) sets received_on = today (UTC)
    let today = fmt_date(&Utc::now().naive_utc().date());
    let mut req = multipart_submit(metadata, "tasks.pdf", b"%PDF-1", &cookie);
    *req.uri_mut() = "/api/document/mo/sk/A/submit".parse().unwrap();
    let (status, _, _) = call(&app, req).await;
    assert_eq!(status, StatusCode::CREATED);
    let (status, _, json) = call(&app, get("/api/round-info/mo/sk/A")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["received_on"], today);
    // duplicate submit -> 409
    let (status, _, json) = call(
        &app,
        multipart_submit(metadata, "tasks.pdf", b"%PDF-1", &cookie),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(json["code"], "conflict");
    // delete -> 200, then list empty, then delete again -> 404
    let (status, _, _) = call(
        &app,
        Request::builder()
            .uri("/api/document/mo/dk/A")
            .method("DELETE")
            .header("content-type", "application/json")
            .header("cookie", &cookie)
            .body(Body::from(
                json!({"document_part":"","document_type":"ul","document_ext":"pdf","is_hungarian":false}).to_string(),
            ))
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, _, json) = call(&app, get("/api/document/mo/dk/A")).await;
    assert_eq!(json.as_array().unwrap().len(), 0);
    let (status, _, json) = call(
        &app,
        Request::builder()
            .uri("/api/document/mo/dk/A")
            .method("DELETE")
            .header("content-type", "application/json")
            .header("cookie", &cookie)
            .body(Body::from(
                json!({"document_part":"","document_type":"ul","document_ext":"pdf","is_hungarian":false}).to_string(),
            ))
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(json["code"], "not_found");
}

#[sqlx::test(migrations = "./migrations")]
async fn document_submit_validation(pool: PgPool) {
    seed(&pool).await;
    let (app, _dir) = test_app(pool);
    let cookie = login_cookie(&app).await;
    // unknown document_type -> 422
    let bad_type = r#"[{"file_index":0,"document_part":"","document_type":"xx","document_ext":"pdf","is_hungarian":false}]"#;
    let (status, _, json) = call(&app, multipart_submit(bad_type, "a.pdf", b"x", &cookie)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(json["code"], "validation_failed");
    // invalid ext (non-alphanumeric) -> 422
    let bad_ext = r#"[{"file_index":0,"document_part":"","document_type":"ul","document_ext":"p df","is_hungarian":false}]"#;
    let (status, _, json) = call(&app, multipart_submit(bad_ext, "a.pdf", b"x", &cookie)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(json["code"], "validation_failed");
    // unknown prc -> 404
    let mut req = multipart_submit(
        r#"[{"file_index":0,"document_part":"","document_type":"ul","document_ext":"pdf","is_hungarian":false}]"#,
        "a.pdf",
        b"x",
        &cookie,
    );
    *req.uri_mut() = "/api/document/mo/xx/A/submit".parse().unwrap();
    let (status, _, json) = call(&app, req).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(json["code"], "not_found");
}

/// Files are written before the DB commit (backlog item 3): an fs failure must leave
/// NO rows behind (the old commit-first order orphaned them and 409-blocked retries).
#[sqlx::test(migrations = "./migrations")]
async fn document_submit_fs_error_leaves_no_rows(pool: PgPool) {
    seed(&pool).await;
    let (app, dir) = test_app(pool);
    let cookie = login_cookie(&app).await;
    // a regular file where the pos directory should be -> create_dir_all fails
    std::fs::write(dir.path().join("mo"), b"blocker").unwrap();
    let metadata = r#"[{"file_index":0,"document_part":"","document_type":"ul","document_ext":"pdf","is_hungarian":false}]"#;
    let (status, _, json) = call(
        &app,
        multipart_submit(metadata, "tasks.pdf", b"%PDF-1", &cookie),
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(json["code"], "internal_error");
    // no orphaned DB rows, no submission-info change
    let (status, _, json) = call(&app, get("/api/document/mo/dk/A")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json.as_array().unwrap().len(), 0);
    let (status, _, json) = call(&app, get("/api/round-info/mo/dk/A")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["received_on"], "20.11.2026"); // seeded value untouched
}

/// Partial fs failure mid-batch: files already written are removed again and the
/// transaction rolls back, so disk and DB stay consistent.
#[sqlx::test(migrations = "./migrations")]
async fn document_submit_partial_fs_error_cleans_up(pool: PgPool) {
    seed(&pool).await;
    let (app, dir) = test_app(pool);
    let cookie = login_cookie(&app).await;
    let yy = school_year_yy();
    let name_ul = document_name("M", 76, "dk", "A", None, "ul", &yy, false, "pdf");
    let name_ri = document_name("M", 76, "dk", "A", None, "ri", &yy, false, "pdf");
    // make the second target path a directory so writing the file fails (EISDIR)
    std::fs::create_dir_all(dir.path().join("mo/dk/A").join(&name_ri)).unwrap();
    let metadata = r#"[{"file_index":0,"document_part":"","document_type":"ul","document_ext":"pdf","is_hungarian":false},{"file_index":0,"document_part":"","document_type":"ri","document_ext":"pdf","is_hungarian":false}]"#;
    let (status, _, json) = call(
        &app,
        multipart_submit(metadata, "tasks.pdf", b"%PDF-1", &cookie),
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(json["code"], "internal_error");
    // the first file was written, then removed again
    assert!(!dir.path().join("mo/dk/A").join(&name_ul).exists());
    // and no rows were committed
    let (status, _, json) = call(&app, get("/api/document/mo/dk/A")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json.as_array().unwrap().len(), 0);
}

/// CORS (backlog item 4): only configured origins receive CORS headers; anything
/// else passes through without `Access-Control-Allow-Origin` (browser blocks it).
#[sqlx::test(migrations = "./migrations")]
async fn cors_only_configured_origins(pool: PgPool) {
    let (app, _dir) = test_app_with_cors(pool, vec!["https://nivam.example".parse().unwrap()]);
    // allowed origin -> ACAO echoed back
    let mut req = get("/api/health");
    req.headers_mut()
        .insert("origin", "https://nivam.example".parse().unwrap());
    let (status, headers, _) = call(&app, req).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers.get("access-control-allow-origin").unwrap(),
        "https://nivam.example"
    );
    // unconfigured origin -> no CORS headers
    let mut req = get("/api/health");
    req.headers_mut()
        .insert("origin", "https://evil.example".parse().unwrap());
    let (status, headers, _) = call(&app, req).await;
    assert_eq!(status, StatusCode::OK);
    assert!(headers.get("access-control-allow-origin").is_none());
}

#[sqlx::test(migrations = "./migrations")]
async fn round_info_update_get_list(pool: PgPool) {
    seed(&pool).await;
    let (app, _dir) = test_app(pool);
    let cookie = login_cookie(&app).await;
    // update existing row (upsert) -> 200
    let (status, _, json) = call(
        &app,
        post_json(
            "/api/round-info/mo/dk/A",
            json!({"received_on": "2026-11-21", "distributed_on": "2026-12-01"}),
            Some(&cookie),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["received_on"], "21.11.2026");
    assert_eq!(json["distributed_on"], "1.12.2026");
    // get reflects it
    let (status, _, json) = call(&app, get("/api/round-info/mo/dk/A")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["received_on"], "21.11.2026");
    assert_eq!(json["distributed_on"], "1.12.2026");
    assert!(!json["updated_on"].as_str().unwrap().is_empty());
    // FK violation (unknown prc) -> 404
    let (status, _, json) = call(
        &app,
        post_json(
            "/api/round-info/mo/xx/A",
            json!({"received_on": "2026-11-21", "distributed_on": null}),
            Some(&cookie),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(json["code"], "not_found");
    // list for the pos -> both rounds present
    let (status, _, json) = call(&app, get("/api/round-info/mo")).await;
    assert_eq!(status, StatusCode::OK);
    let rows = json.as_array().unwrap();
    assert_eq!(rows.len(), 2);
    let dk = rows.iter().find(|r| r["round_code"] == "dk").unwrap();
    assert_eq!(dk["received_on"], "21.11.2026");
    assert_eq!(dk["starts_on"], "1.12.2026");
}

/// Read handlers map DB errors to 500 instead of panicking.
#[sqlx::test(migrations = "./migrations")]
async fn read_handlers_db_error_500(pool: PgPool) {
    seed(&pool).await;
    let (app, _dir) = test_app(pool.clone());
    sqlx::query!("drop table pos cascade")
        .execute(&pool)
        .await
        .unwrap();
    for uri in ["/api/terminovnik", "/api/podklady/mo/dk/A", "/api/timeline"] {
        let (status, _, json) = call(&app, get(uri)).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{uri}");
        assert_eq!(json["code"], "internal_error", "{uri}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn timeline(pool: PgPool) {
    seed(&pool).await;
    let (app, _dir) = test_app(pool);
    let (status, _, json) = call(&app, get("/api/timeline")).await;
    assert_eq!(status, StatusCode::OK);
    let rows = json.as_array().unwrap();
    assert_eq!(rows.len(), 2);
    let dk = rows.iter().find(|r| r["round_code"] == "dk").unwrap();
    assert_eq!(dk["pos_code"], "mo");
    assert_eq!(dk["human_code"], "MO");
    assert_eq!(dk["round_label"], "Domáce kolo");
    assert_eq!(dk["starts_on"], "2026-12-01");
    assert_eq!(dk["ends_on"], Value::Null);
    assert_eq!(dk["is_do"], false);
    assert_eq!(dk["received_on"], "2026-11-20");
    let sk = rows.iter().find(|r| r["round_code"] == "sk").unwrap();
    assert_eq!(sk["is_do"], true);
    assert_eq!(sk["ends_on"], "2026-12-09");
    assert_eq!(sk["received_on"], Value::Null);
}

// ---- ADR-004 role model ----

const SUBMIT_META: &str = r#"[{"file_index":0,"document_part":"","document_type":"ul","document_ext":"pdf","is_hungarian":false}]"#;

fn delete_body() -> Value {
    json!({"document_part":"","document_type":"ul","document_ext":"pdf","is_hungarian":false})
}

/// All read routes stay anonymous (ADR-004): public pages deep-link to podklady.
#[sqlx::test(migrations = "./migrations")]
async fn public_gets_stay_anonymous(pool: PgPool) {
    seed(&pool).await;
    let (app, _dir) = test_app(pool);
    for uri in [
        "/api/health",
        "/api/terminovnik",
        "/api/timeline",
        "/api/enum/pos",
        "/api/podklady/mo/dk/A",
        "/api/document/mo/dk/A",
        "/api/round-info/mo",
        "/api/round-info/mo/dk/A",
    ] {
        let (status, _, _) = call(&app, get(uri)).await;
        assert_eq!(status, StatusCode::OK, "GET {uri} should be anonymous");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn me_requires_auth(pool: PgPool) {
    seed(&pool).await;
    let (app, _dir) = test_app(pool);
    let (status, _, json) = call(&app, get("/api/me")).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(json["code"], "unauthorized");
}

/// docs/009: /api/me carries the led categories per role assignment (auth-bar display).
#[sqlx::test(migrations = "./migrations")]
async fn me_includes_role_categories(pool: PgPool) {
    seed(&pool).await;
    let uid = add_user(&pool, "leader").await;
    grant_role(&pool, uid, "author_leader", "mo").await;
    grant_category(&pool, uid, "mo", "A").await;
    let (app, _dir) = test_app(pool);
    let cookie = login_cookie_as(&app, "leader").await;
    let (status, _, json) = call(&app, get_cookie("/api/me", &cookie)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["username"], "leader");
    assert_eq!(json["type"], "competition_official");
    assert_eq!(
        json["roles"],
        json!([{ "role": "author_leader", "pos_code": "mo", "categories": ["A"] }])
    );
}

/// docs/009: POST /api/me/password — old password + confirmation required; on success
/// all sessions are invalidated (cookie fingerprint) and only the new password logs in.
#[sqlx::test(migrations = "./migrations")]
async fn change_password_invalidates_sessions(pool: PgPool) {
    seed(&pool).await;
    let (app, _dir) = test_app(pool);
    let cookie = login_cookie(&app).await;
    let body = |old: &str, new: &str, confirm: &str| json!({"old_password": old, "new_password": new, "confirm_new_password": confirm});
    // anonymous -> 401
    let (status, _, json) = call(
        &app,
        post_json(
            "/api/me/password",
            body("x", "newsecret1", "newsecret1"),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(json["code"], "unauthorized");
    // confirm mismatch -> 422
    let (status, _, json) = call(
        &app,
        post_json(
            "/api/me/password",
            body(TEST_PASSWORD, "newsecret1", "other123"),
            Some(&cookie),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(json["code"], "validation_failed");
    // too-short new password -> 422 (same rule as activation, users::validate_password)
    let (status, _, _) = call(
        &app,
        post_json(
            "/api/me/password",
            body(TEST_PASSWORD, "short", "short"),
            Some(&cookie),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    // wrong old password -> 401
    let (status, _, json) = call(
        &app,
        post_json(
            "/api/me/password",
            body("wrong-old", "newsecret1", "newsecret1"),
            Some(&cookie),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(json["code"], "unauthorized");
    // success -> 204
    let (status, _, _) = call(
        &app,
        post_json(
            "/api/me/password",
            body(TEST_PASSWORD, "newsecret1", "newsecret1"),
            Some(&cookie),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    // the old session cookie is now invalid (password fingerprint changed)
    let (status, _, _) = call(&app, get_cookie("/api/me", &cookie)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    // old password no longer logs in; the new password does
    let (status, _, _) = call(
        &app,
        post_json(
            "/api/login",
            json!({"username": "admin", "password_hash": TEST_PASSWORD}),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, headers, _) = call(
        &app,
        post_json(
            "/api/login",
            json!({"username": "admin", "password_hash": "newsecret1"}),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let new_cookie = headers
        .get("set-cookie")
        .unwrap()
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();
    let (status, _, json) = call(&app, get_cookie("/api/me", &new_cookie)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["username"], "admin");
}

/// Write routes reject anonymous requests with 401 before any role check.
#[sqlx::test(migrations = "./migrations")]
async fn writes_require_auth(pool: PgPool) {
    seed(&pool).await;
    let (app, _dir) = test_app(pool);
    let (status, _, json) = call(
        &app,
        multipart_submit(SUBMIT_META, "x.pdf", b"x", "nivam_session=bad"),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(json["code"], "unauthorized");
    let (status, _, json) = call(
        &app,
        delete_json("/api/document/mo/dk/A", delete_body(), None),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(json["code"], "unauthorized");
    let (status, _, json) = call(
        &app,
        post_json(
            "/api/round-info/mo/dk/A",
            json!({"received_on": "2027-01-15", "distributed_on": null}),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(json["code"], "unauthorized");
    // user-management writes are admin routes: anonymous -> 401
    let (status, _, json) = call(
        &app,
        post_json("/api/users", json!([{"username": "x"}]), None),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(json["code"], "unauthorized");
    let (status, _, json) = call(&app, get("/api/users")).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(json["code"], "unauthorized");
}

/// The administrator can submit, delete and update round-info.
#[sqlx::test(migrations = "./migrations")]
async fn admin_full_access(pool: PgPool) {
    seed(&pool).await;
    let (app, _dir) = test_app(pool);
    let cookie = login_cookie(&app).await;
    let (status, _, _) = call(
        &app,
        multipart_submit(SUBMIT_META, "tasks.pdf", b"%PDF-1", &cookie),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let (status, _, _) = call(
        &app,
        delete_json("/api/document/mo/dk/A", delete_body(), Some(&cookie)),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = call(
        &app,
        post_json(
            "/api/round-info/mo/dk/A",
            json!({"received_on": "2027-01-15", "distributed_on": null}),
            Some(&cookie),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
}

/// Round-info update is admin-only: chairman and author-leader get 403 forbidden.
#[sqlx::test(migrations = "./migrations")]
async fn round_info_admin_only(pool: PgPool) {
    seed(&pool).await;
    let (app, _dir) = test_app(pool.clone());
    let chair = add_user(&pool, "chair").await;
    grant_role(&pool, chair, "chairman", "mo").await;
    let leader = add_user(&pool, "leader").await;
    grant_role(&pool, leader, "author_leader", "mo").await;
    grant_category(&pool, leader, "mo", "A").await;
    for username in ["chair", "leader"] {
        let cookie = login_cookie_as(&app, username).await;
        let (status, _, json) = call(
            &app,
            post_json(
                "/api/round-info/mo/dk/A",
                json!({"received_on": "2027-01-15", "distributed_on": null}),
                Some(&cookie),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{username}");
        assert_eq!(json["code"], "forbidden", "{username}");
    }
    // admin still can
    let cookie = login_cookie(&app).await;
    let (status, _, _) = call(
        &app,
        post_json(
            "/api/round-info/mo/dk/A",
            json!({"received_on": "2027-01-15", "distributed_on": null}),
            Some(&cookie),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
}

/// Chairman may submit/delete in own pos only; another pos -> 403.
#[sqlx::test(migrations = "./migrations")]
async fn chairman_scoped_to_own_pos(pool: PgPool) {
    seed(&pool).await;
    // second pos fo with category A and prc dk/A
    sqlx::query!("insert into pos (code, human_code, name, abbrev, volume, activity_code) values ('fo','FO','Fyzikálna olympiáda','F',76,null)")
        .execute(&pool).await.unwrap();
    sqlx::query!("insert into pos_category (pos_code, category_code, category_code_document) values ('fo','A','A')")
        .execute(&pool).await.unwrap();
    sqlx::query!("insert into pos_round_category (pos_code, round_code, category_code, starts_on, ends_on, is_do, has_mtz) values ('fo','dk','A','2026-12-01'::date,null,false,false)")
        .execute(&pool).await.unwrap();
    let (app, _dir) = test_app(pool.clone());
    let chair = add_user(&pool, "chair").await;
    grant_role(&pool, chair, "chairman", "mo").await;
    let cookie = login_cookie_as(&app, "chair").await;
    // own pos: submit 201, delete 200
    let (status, _, _) = call(
        &app,
        multipart_submit(SUBMIT_META, "tasks.pdf", b"%PDF-1", &cookie),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let (status, _, _) = call(
        &app,
        delete_json("/api/document/mo/dk/A", delete_body(), Some(&cookie)),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    // other pos: 403 on submit and delete
    let (status, _, json) = call(
        &app,
        multipart_submit_uri(
            "/api/document/fo/dk/A/submit",
            SUBMIT_META,
            "b.pdf",
            b"x",
            &cookie,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(json["code"], "forbidden");
    let (status, _, _) = call(
        &app,
        delete_json("/api/document/fo/dk/A", delete_body(), Some(&cookie)),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

/// Author-leader: explicit category list only; empty list = no categories.
#[sqlx::test(migrations = "./migrations")]
async fn author_leader_explicit_categories(pool: PgPool) {
    seed(&pool).await;
    // extra category B in mo with prc dk/B
    sqlx::query!("insert into pos_category (pos_code, category_code, category_code_document) values ('mo','B','B')")
        .execute(&pool).await.unwrap();
    sqlx::query!("insert into pos_round_category (pos_code, round_code, category_code, starts_on, ends_on, is_do, has_mtz) values ('mo','dk','B','2026-12-01'::date,null,false,false)")
        .execute(&pool).await.unwrap();
    let (app, _dir) = test_app(pool.clone());
    let leader = add_user(&pool, "leader").await;
    grant_role(&pool, leader, "author_leader", "mo").await;
    grant_category(&pool, leader, "mo", "A").await;
    let empty = add_user(&pool, "empty").await;
    grant_role(&pool, empty, "author_leader", "mo").await;
    let cookie = login_cookie_as(&app, "leader").await;
    // listed category A: submit 201, delete 200
    let (status, _, _) = call(
        &app,
        multipart_submit(SUBMIT_META, "tasks.pdf", b"%PDF-1", &cookie),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let (status, _, _) = call(
        &app,
        delete_json("/api/document/mo/dk/A", delete_body(), Some(&cookie)),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    // unlisted category B: 403
    let (status, _, json) = call(
        &app,
        multipart_submit_uri(
            "/api/document/mo/dk/B/submit",
            SUBMIT_META,
            "b.pdf",
            b"x",
            &cookie,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(json["code"], "forbidden");
    // leader with empty category list: 403 even in A (guard runs before the 409 check)
    let cookie2 = login_cookie_as(&app, "empty").await;
    let (status, _, json) =
        call(&app, multipart_submit(SUBMIT_META, "c.pdf", b"x", &cookie2)).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(json["code"], "forbidden");
}

/// Roles are resolved from the DB on every request: revocation applies to an
/// existing session cookie immediately (ADR-004).
#[sqlx::test(migrations = "./migrations")]
async fn role_revoked_immediately(pool: PgPool) {
    seed(&pool).await;
    let (app, _dir) = test_app(pool.clone());
    let leader = add_user(&pool, "leader").await;
    grant_role(&pool, leader, "author_leader", "mo").await;
    grant_category(&pool, leader, "mo", "A").await;
    let cookie = login_cookie_as(&app, "leader").await;
    let (status, _, _) = call(&app, multipart_submit(SUBMIT_META, "a.pdf", b"x", &cookie)).await;
    assert_eq!(status, StatusCode::CREATED);
    sqlx::query!(
        "delete from app_user_role_category where user_id = $1",
        leader
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!("delete from app_user_role where user_id = $1", leader)
        .execute(&pool)
        .await
        .unwrap();
    let (status, _, json) = call(&app, multipart_submit(SUBMIT_META, "b.pdf", b"x", &cookie)).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(json["code"], "forbidden");
}

/// Every /api/users route is admin-only (docs/007-user-mgmt): non-admin -> 403, anon -> 401.
#[sqlx::test(migrations = "./migrations")]
async fn users_routes_admin_only(pool: PgPool) {
    seed(&pool).await;
    let (app, _dir) = test_app(pool.clone());
    let chairman = add_user(&pool, "veduci").await;
    grant_role(&pool, chairman, "chairman", "mo").await;
    let chair_cookie = login_cookie_as(&app, "veduci").await;
    let admin_cookie = login_cookie(&app).await;

    for req in [
        get_cookie("/api/users", &chair_cookie),
        post_json(
            "/api/users",
            json!([{"username": "x"}]),
            Some(&chair_cookie),
        ),
        put_json(
            "/api/role-mapping",
            json!({"poses": []}),
            Some(&chair_cookie),
        ),
        post_json(
            "/api/users/1/activation-token",
            json!({}),
            Some(&chair_cookie),
        ),
        post_json("/api/users/1/disable", json!({}), Some(&chair_cookie)),
        post_json("/api/users/1/reactivate", json!({}), Some(&chair_cookie)),
        post_json("/api/users/1/reset", json!({}), Some(&chair_cookie)),
        post_json("/api/users/1/remove", json!({}), Some(&chair_cookie)),
        // docs/010: GET /api/users/{id} is admin-or-owner — another user's id is 403
        get_cookie("/api/users/1", &chair_cookie),
    ] {
        let (status, _, json) = call(&app, req).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "non-admin should get 403");
        assert_eq!(json["code"], "forbidden");
    }
    let (status, _, _) = call(&app, post_json("/api/users/1/disable", json!({}), None)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // admin list contains the seeded admin with its administrator role
    let (status, _, json) = call(&app, get_cookie("/api/users", &admin_cookie)).await;
    assert_eq!(status, StatusCode::OK);
    let admin_row = json
        .as_array()
        .unwrap()
        .iter()
        .find(|u| u["username"] == "admin")
        .unwrap()
        .clone();
    assert_eq!(admin_row["state"], "active");
    assert_eq!(admin_row["type"], "admin");
    assert_eq!(admin_row["created_by"], Value::Null);
    assert_eq!(
        admin_row["roles"],
        json!([{ "role": "administrator", "pos_code": "", "categories": [] }])
    );
}

/// Bulk create validation (docs/008): POST /api/users takes a LIST of {username} — 201
/// with one activation token per user (state 'pending_activation', type
/// 'competition_official', single tx), 409 on a username already in the DB, 422 with a
/// per-row `errors` array on invalid/duplicate/empty rows. Roles are assigned separately
/// via the whole-mapping PUT /api/role-mapping.
#[sqlx::test(migrations = "./migrations")]
async fn user_create_validation(pool: PgPool) {
    seed(&pool).await;
    let (app, _dir) = test_app(pool);
    let cookie = login_cookie(&app).await;

    let create = |body: Value| post_json("/api/users", body, Some(&cookie));
    let put_rm = |body: Value| put_json("/api/role-mapping", body, Some(&cookie));
    let roles_of = |json: &Value, uid: i32| {
        json.as_array()
            .unwrap()
            .iter()
            .find(|u| u["id"].as_i64().unwrap() as i32 == uid)
            .unwrap()["roles"]
            .clone()
    };
    let username_exists = |json: &Value, name: &str| {
        json.as_array()
            .unwrap()
            .iter()
            .any(|u| u["username"] == name)
    };

    // happy path: 201 list, state pending_activation, token issued, type competition_official
    let (status, _, json) = call(
        &app,
        create(json!([{"username": "veduci.mo"}, {"username": "dalsi"}])),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let arr = json.as_array().unwrap();
    assert_eq!(arr.len(), 2);
    assert_eq!(arr[0]["state"], "pending_activation");
    assert_eq!(arr[0]["type"], "competition_official");
    assert_eq!(arr[0]["created_by"], "admin");
    assert_eq!(arr[0]["roles"], json!([]));
    assert_eq!(arr[0]["activation_token"].as_str().unwrap().len(), 36);
    assert_ne!(
        arr[0]["activation_token"].as_str().unwrap(),
        arr[1]["activation_token"].as_str().unwrap()
    );
    let uid = arr[0]["id"].as_i64().unwrap() as i32;

    // roles are assigned via the whole-mapping PUT: chairman of mo -> 200
    let (status, _, json) = call(
        &app,
        put_rm(json!({"poses": [{"pos_code": "mo", "chairman": uid, "leaders": []}]})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["poses"][0]["chairman"]["id"], json!(uid));
    let (_, _, json) = call(&app, get_cookie("/api/users", &cookie)).await;
    assert_eq!(
        roles_of(&json, uid),
        json!([{ "role": "chairman", "pos_code": "mo", "categories": [] }])
    );

    // duplicate username (already in DB) -> 409, and NOTHING from the list is created
    let (status, _, json) = call(
        &app,
        create(json!([{"username": "novy"}, {"username": "veduci.mo"}])),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(json["code"], "conflict");
    let (_, _, json) = call(&app, get_cookie("/api/users", &cookie)).await;
    assert!(!username_exists(&json, "novy"));

    // per-row 422: bad usernames + duplicate within the list -> errors[] with 1-based rows
    let too_long = "a".repeat(65);
    let (status, _, json) = call(
        &app,
        create(
            json!([{"username": "ok_user"}, {"username": "ab"}, {"username": "UPPER"}, {"username": too_long}, {"username": "ok_user"}]),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(json["code"], "validation_failed");
    let errs = json["errors"].as_array().unwrap();
    let rows: Vec<i64> = errs.iter().map(|e| e["row"].as_i64().unwrap()).collect();
    assert_eq!(rows, vec![2, 3, 4, 5]);
    assert!(errs.iter().all(|e| e["field"] == "username"));
    // nothing created
    let (_, _, json) = call(&app, get_cookie("/api/users", &cookie)).await;
    assert!(!username_exists(&json, "ok_user"));

    // empty list -> 422
    let (status, _, json) = call(&app, create(json!([]))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(json["code"], "validation_failed");
    // the removed single-create 'type' field is rejected (deny_unknown_fields), not ignored
    let (status, _, json) = call(
        &app,
        create(json!([{"username": "xadmin", "type": "admin"}])),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(json["code"], "validation_failed");

    // admin-type user in the mapping -> 403 (only competition_official users hold pos roles)
    let (_, _, json) = call(&app, get_cookie("/api/users", &cookie)).await;
    let admin_id = json
        .as_array()
        .unwrap()
        .iter()
        .find(|u| u["username"] == "admin")
        .unwrap()["id"]
        .as_i64()
        .unwrap() as i32;
    let mo = |chairman: Value, leaders: Value| json!({"poses": [{"pos_code": "mo", "chairman": chairman, "leaders": leaders}]});
    let (status, _, json) = call(&app, put_rm(mo(json!(admin_id), json!([])))).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(json["code"], "forbidden");
    // unknown user id in the mapping -> 404
    let (status, _, json) = call(&app, put_rm(mo(json!(9999), json!([])))).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(json["code"], "not_found");
    // author_leader with unknown category -> 422
    let (status, _, _) = call(
        &app,
        put_rm(mo(
            json!(null),
            json!([{"user_id": uid, "categories": ["Z"]}]),
        )),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    // duplicate leader user_id in the payload -> 422
    let dup_leaders = json!([
        {"user_id": uid, "categories": ["A"]},
        {"user_id": uid, "categories": ["A"]}
    ]);
    let (status, _, _) = call(&app, put_rm(mo(json!(null), dup_leaders))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    // replace semantics: mapping without chairman -> uid becomes author_leader mo A only
    let (status, _, _) = call(
        &app,
        put_rm(mo(
            json!(null),
            json!([{"user_id": uid, "categories": ["A"]}]),
        )),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, _, json) = call(&app, get_cookie("/api/users", &cookie)).await;
    assert_eq!(
        roles_of(&json, uid),
        json!([{ "role": "author_leader", "pos_code": "mo", "categories": ["A"] }])
    );
}

/// Category overlap between two author_leaders of one pos inside the SAME bulk payload ->
/// 409. Replace semantics: re-PUTting the current mapping is fine (old pos rows are replaced
/// first, so there is no self-conflict); a category held by another user is simply taken over.
#[sqlx::test(migrations = "./migrations")]
async fn author_leader_category_overlap_409(pool: PgPool) {
    seed(&pool).await;
    sqlx::query!("insert into pos_category (pos_code, category_code, category_code_document) values ('mo','B','B')")
        .execute(&pool)
        .await
        .unwrap();
    let (app, _dir) = test_app(pool);
    let cookie = login_cookie(&app).await;
    let mk = |u: &str| post_json("/api/users", json!([{"username": u}]), Some(&cookie));
    let put_mo = |chairman: Value, leaders: Value| {
        put_json(
            "/api/role-mapping",
            json!({"poses": [{"pos_code": "mo", "chairman": chairman, "leaders": leaders}]}),
            Some(&cookie),
        )
    };

    let (status, _, json) = call(&app, mk("leader.a")).await;
    assert_eq!(status, StatusCode::CREATED);
    let a_id = json[0]["id"].as_i64().unwrap() as i32;
    let (status, _, _) = call(
        &app,
        put_mo(json!(null), json!([{"user_id": a_id, "categories": ["A"]}])),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, json) = call(&app, mk("leader.b")).await;
    assert_eq!(status, StatusCode::CREATED);
    let b_id = json[0]["id"].as_i64().unwrap() as i32;
    // in-payload overlap (both claim A) -> 409
    let (status, _, json) = call(
        &app,
        put_mo(
            json!(null),
            json!([{"user_id": a_id, "categories": ["A"]}, {"user_id": b_id, "categories": ["A"]}]),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(json["code"], "conflict");
    // disjoint categories -> 200
    let (status, _, _) = call(
        &app,
        put_mo(
            json!(null),
            json!([{"user_id": a_id, "categories": ["A"]}, {"user_id": b_id, "categories": ["B"]}]),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    // re-PUT the same mapping (self) -> 200, replace semantics, no conflict
    let (status, _, _) = call(
        &app,
        put_mo(
            json!(null),
            json!([{"user_id": a_id, "categories": ["A"]}, {"user_id": b_id, "categories": ["B"]}]),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    // replace with only b leading B: a loses the mo role entirely (not in the payload)
    let (status, _, _) = call(
        &app,
        put_mo(json!(null), json!([{"user_id": b_id, "categories": ["B"]}])),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, json) = call(&app, get_cookie("/api/users", &cookie)).await;
    assert_eq!(status, StatusCode::OK);
    let roles_of = |uid: i32| {
        json.as_array()
            .unwrap()
            .iter()
            .find(|u| u["id"].as_i64().unwrap() as i32 == uid)
            .unwrap()["roles"]
            .clone()
    };
    assert_eq!(roles_of(a_id), json!([]));
    assert_eq!(
        roles_of(b_id),
        json!([{ "role": "author_leader", "pos_code": "mo", "categories": ["B"] }])
    );
}

/// Whole-mapping bulk (docs/008): PUT /api/role-mapping is the ONLY writer of pos-scoped
/// roles; it replaces the mapping of ALL poses in one transaction (RFC 9110 PUT replace
/// semantics on the collection — poses not listed are emptied; one chairman per pos via DB
/// unique index; one pos per user enforced within the payload, moves between poses in one
/// PUT allowed because old rows are replaced by the same tx). 401/403/404/409/422
/// matrix, incl. 403 when an admin-type user is referenced.
#[sqlx::test(migrations = "./migrations")]
async fn role_mapping_bulk(pool: PgPool) {
    seed(&pool).await;
    sqlx::query!("insert into pos (code, human_code, name, abbrev, volume, activity_code) values ('fo','FO','Fyzikálna olympiáda','F',67,null)")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query!("insert into pos_category (pos_code, category_code, category_code_document) values ('mo','B','B'), ('fo','X','X')")
        .execute(&pool)
        .await
        .unwrap();
    let (app, _dir) = test_app(pool.clone());
    let admin = login_cookie(&app).await;
    let u1 = add_user(&pool, "leader1").await;
    let u2 = add_user(&pool, "leader2").await;
    let u3 = add_user(&pool, "other").await;
    let nonadmin = login_cookie_as(&app, "leader1").await;

    let put = |body: Value| put_json("/api/role-mapping", body, Some(&admin));
    let mo = |chairman: Value, leaders: Value| json!({"pos_code": "mo", "chairman": chairman, "leaders": leaders});
    let fo = |chairman: Value, leaders: Value| json!({"pos_code": "fo", "chairman": chairman, "leaders": leaders});

    // anon -> 401, non-admin -> 403
    let (status, _, _) = call(
        &app,
        put_json("/api/role-mapping", json!({"poses": []}), None),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _, json) = call(
        &app,
        put_json("/api/role-mapping", json!({"poses": []}), Some(&nonadmin)),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(json["code"], "forbidden");
    // unknown pos -> 404
    let (status, _, _) = call(
        &app,
        put(json!({"poses": [{"pos_code": "xx", "chairman": null, "leaders": []}]})),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // duplicate pos_code in the payload -> 422
    let (status, _, _) = call(
        &app,
        put(json!({"poses": [mo(json!(null), json!([])), mo(json!(null), json!([]))]})),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    // unknown user id -> 404
    let (status, _, _) = call(&app, put(json!({"poses": [mo(json!(9999), json!([]))]}))).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // happy path: mo chairman u1, leaders u2 [A], u3 [B]
    let (status, _, json) = call(
        &app,
        put(json!({"poses": [mo(
            json!(u1),
            json!([{"user_id": u2, "categories": ["A"]}, {"user_id": u3, "categories": ["B"]}])
        )]})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["poses"][0]["pos_code"], "mo");
    assert_eq!(json["poses"][0]["chairman"]["id"], json!(u1));
    assert_eq!(json["poses"][0]["leaders"].as_array().unwrap().len(), 2);
    let (status, _, json) = call(&app, get_cookie("/api/users", &admin)).await;
    assert_eq!(status, StatusCode::OK);
    let roles_of = |json: &Value, uid: i32| {
        json.as_array()
            .unwrap()
            .iter()
            .find(|u| u["id"].as_i64().unwrap() as i32 == uid)
            .unwrap()["roles"]
            .clone()
    };
    assert_eq!(
        roles_of(&json, u1),
        json!([{ "role": "chairman", "pos_code": "mo", "categories": [] }])
    );
    assert_eq!(
        roles_of(&json, u2),
        json!([{ "role": "author_leader", "pos_code": "mo", "categories": ["A"] }])
    );

    // admin-type user referenced in the mapping -> 403 (chairman and leader positions)
    let admin_id: i32 = sqlx::query_scalar!("select id from app_user where username = 'admin'")
        .fetch_one(&pool)
        .await
        .unwrap();
    let fo_chair_admin = json!({"poses": [fo(json!(admin_id), json!([]))]});
    let (status, _, json) = call(&app, put(fo_chair_admin)).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(json["code"], "forbidden");
    let fo_lead_admin =
        json!({"poses": [fo(json!(null), json!([{"user_id": admin_id, "categories": ["X"]}]))]});
    let (status, _, json) = call(&app, put(fo_lead_admin)).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(json["code"], "forbidden");

    // one user assigned in two different poses within the payload -> 409
    let cross_pos = json!({"poses": [
        mo(json!(null), json!([{"user_id": u2, "categories": ["A"]}])) ,
        fo(json!(null), json!([{"user_id": u2, "categories": ["X"]}]))
    ]});
    let (status, _, json) = call(&app, put(cross_pos)).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(json["code"], "conflict");
    // category overlap within one pos in the payload -> 409
    let overlap = json!({"poses": [mo(
        json!(null),
        json!([{"user_id": u2, "categories": ["A"]}, {"user_id": u3, "categories": ["A"]}])
    )]});
    let (status, _, json) = call(&app, put(overlap)).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(json["code"], "conflict");
    // unknown category for the pos -> 422
    let bad_cat =
        json!({"poses": [mo(json!(null), json!([{"user_id": u2, "categories": ["Z"]}]))]});
    let (status, _, _) = call(&app, put(bad_cat)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    // failed PUTs above changed nothing: u1 chairs mo, u2 leads A, u3 leads B
    let (_, _, json) = call(&app, get_cookie("/api/users", &admin)).await;
    assert_eq!(
        roles_of(&json, u1),
        json!([{ "role": "chairman", "pos_code": "mo", "categories": [] }])
    );
    assert_eq!(
        roles_of(&json, u2),
        json!([{ "role": "author_leader", "pos_code": "mo", "categories": ["A"] }])
    );
    assert_eq!(
        roles_of(&json, u3),
        json!([{ "role": "author_leader", "pos_code": "mo", "categories": ["B"] }])
    );

    // multi-pos replace in ONE PUT: mo (u1 chairman, u2 [A]) + fo (u3 [X]) — u3 moves mo -> fo
    let both = json!({"poses": [
        mo(json!(u1), json!([{"user_id": u2, "categories": ["A"]}])) ,
        fo(json!(null), json!([{"user_id": u3, "categories": ["X"]}]))
    ]});
    let (status, _, _) = call(&app, put(both)).await;
    assert_eq!(status, StatusCode::OK);
    let (_, _, json) = call(&app, get_cookie("/api/users", &admin)).await;
    assert_eq!(
        roles_of(&json, u3),
        json!([{ "role": "author_leader", "pos_code": "fo", "categories": ["X"] }])
    );
    assert_eq!(
        roles_of(&json, u1),
        json!([{ "role": "chairman", "pos_code": "mo", "categories": [] }])
    );

    // poses NOT listed in the payload are emptied: submit only fo -> mo loses u1/u2
    let only_fo =
        json!({"poses": [fo(json!(null), json!([{"user_id": u3, "categories": ["X"]}]))]});
    let (status, _, _) = call(&app, put(only_fo)).await;
    assert_eq!(status, StatusCode::OK);
    let (_, _, json) = call(&app, get_cookie("/api/users", &admin)).await;
    assert_eq!(roles_of(&json, u1), json!([]));
    assert_eq!(roles_of(&json, u2), json!([]));
    assert_eq!(
        roles_of(&json, u3),
        json!([{ "role": "author_leader", "pos_code": "fo", "categories": ["X"] }])
    );
}

/// Full lifecycle (docs/007 flows 1-4): create -> token -> activate -> login -> disable
/// (session dies) -> reactivate -> reset -> token for disabled -> remove (hidden, 404).
#[sqlx::test(migrations = "./migrations")]
async fn user_lifecycle_and_activation(pool: PgPool) {
    seed(&pool).await;
    let (app, _dir) = test_app(pool.clone());
    let admin = login_cookie(&app).await;

    // 1. admin bulk-creates the user (list body; token issued immediately), assigns roles via PUT
    let (status, _, json) = call(
        &app,
        post_json("/api/users", json!([{"username": "novak"}]), Some(&admin)),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(json[0]["state"], "pending_activation");
    assert_eq!(json[0]["type"], "competition_official");
    assert!(json[0]["activation_token"].as_str().is_some());
    let uid = json[0]["id"].as_i64().unwrap() as i32;
    let (status, _, json) = call(
        &app,
        put_json(
            "/api/role-mapping",
            json!({"poses": [{"pos_code": "mo", "chairman": uid, "leaders": []}]}),
            Some(&admin),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["poses"][0]["chairman"]["id"], json!(uid));
    // pending_activation user cannot log in (no password yet) -> 401
    let (status, _, _) = call(
        &app,
        post_json(
            "/api/login",
            json!({"username": "novak", "password_hash": "whatever123"}),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // 2. admin issues an activation token
    let (status, _, json) = call(
        &app,
        post_json(
            &format!("/api/users/{uid}/activation-token"),
            json!({}),
            Some(&admin),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let token = json["activation_token"].as_str().unwrap().to_string();
    // token on an active user -> 409 (checked later after activation)

    // anon GET token -> username; unknown token -> 404 (not 401)
    let (status, _, json) = call(&app, get(&format!("/api/activation/{token}"))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["username"], "novak");
    let (status, _, json) = call(
        &app,
        get("/api/activation/00000000-0000-0000-0000-000000000000"),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(json["code"], "not_found");

    // 3. anon activation: short password -> 422; good -> 201; reuse -> 409; GET used -> 404
    let (status, _, json) = call(
        &app,
        post_json(
            &format!("/api/activation/{token}"),
            json!({"password": "short"}),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(json["code"], "validation_failed");
    let (status, _, json) = call(
        &app,
        post_json(
            &format!("/api/activation/{token}"),
            json!({"password": "novak-heslo-1"}),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(json["username"], "novak");
    let (status, _, json) = call(
        &app,
        post_json(
            &format!("/api/activation/{token}"),
            json!({"password": "druhe-heslo-2"}),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(json["code"], "conflict");
    let (status, _, _) = call(&app, get(&format!("/api/activation/{token}"))).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // token on now-active user -> 409
    let (status, _, json) = call(
        &app,
        post_json(
            &format!("/api/users/{uid}/activation-token"),
            json!({}),
            Some(&admin),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(json["code"], "conflict");

    // 4. active user can log in and hold a session (activation password, not TEST_PASSWORD)
    let (status, headers, _) = call(
        &app,
        post_json(
            "/api/login",
            json!({"username": "novak", "password_hash": "novak-heslo-1"}),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let user_cookie = headers
        .get("set-cookie")
        .unwrap()
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();
    let (status, _, _) = call(&app, get_cookie("/api/me", &user_cookie)).await;
    assert_eq!(status, StatusCode::OK);

    // disable -> session dies on next request, login blocked
    let (status, _, json) = call(
        &app,
        post_json(
            &format!("/api/users/{uid}/disable"),
            json!({}),
            Some(&admin),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["state"], "disabled");
    let (status, _, _) = call(&app, get_cookie("/api/me", &user_cookie)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _, _) = call(
        &app,
        post_json(
            "/api/login",
            json!({"username": "novak", "password_hash": "novak-heslo-1"}),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    // invalid transition: disable again -> 409
    let (status, _, json) = call(
        &app,
        post_json(
            &format!("/api/users/{uid}/disable"),
            json!({}),
            Some(&admin),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(json["code"], "conflict");

    // reactivate -> active again
    let (status, _, json) = call(
        &app,
        post_json(
            &format!("/api/users/{uid}/reactivate"),
            json!({}),
            Some(&admin),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["state"], "active");
    let (status, _, _) = call(
        &app,
        post_json(
            "/api/login",
            json!({"username": "novak", "password_hash": "novak-heslo-1"}),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // disable, then reset -> roles stripped, still disabled; fresh token allowed for disabled
    call(
        &app,
        post_json(
            &format!("/api/users/{uid}/disable"),
            json!({}),
            Some(&admin),
        ),
    )
    .await;
    let (status, _, json) = call(
        &app,
        post_json(&format!("/api/users/{uid}/reset"), json!({}), Some(&admin)),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["state"], "disabled");
    assert_eq!(json["roles"], json!([]));
    let (status, _, json) = call(
        &app,
        post_json(
            &format!("/api/users/{uid}/activation-token"),
            json!({}),
            Some(&admin),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let token2 = json["activation_token"].as_str().unwrap().to_string();
    assert_ne!(token, token2);
    // issuing the token moved the user to pending_activation; disable (allowed) before remove
    let (status, _, _) = call(
        &app,
        post_json(
            &format!("/api/users/{uid}/disable"),
            json!({}),
            Some(&admin),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // remove -> 200, hidden from list, all further actions 404
    let (status, _, json) = call(
        &app,
        post_json(&format!("/api/users/{uid}/remove"), json!({}), Some(&admin)),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["state"], "removed");
    let (status, _, json) = call(&app, get_cookie("/api/users", &admin)).await;
    assert_eq!(status, StatusCode::OK);
    assert!(json
        .as_array()
        .unwrap()
        .iter()
        .all(|u| u["username"] != "novak"));
    let (status, _, json) = call(
        &app,
        post_json(
            &format!("/api/users/{uid}/disable"),
            json!({}),
            Some(&admin),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(json["code"], "not_found");
    // unknown id -> 404
    let (status, _, _) = call(
        &app,
        post_json("/api/users/9999/remove", json!({}), Some(&admin)),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // activation with the removed user's token -> 404
    let (status, _, _) = call(&app, get(&format!("/api/activation/{token2}"))).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

/// Expired activation token -> 404 on both GET and POST (indistinguishable from unknown).
#[sqlx::test(migrations = "./migrations")]
async fn activation_token_expired_404(pool: PgPool) {
    seed(&pool).await;
    let (app, _dir) = test_app(pool.clone());
    let admin = login_cookie(&app).await;
    let (status, _, json) = call(
        &app,
        post_json("/api/users", json!([{"username": "stary"}]), Some(&admin)),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let uid = json[0]["id"].as_i64().unwrap() as i32;
    let (status, _, json) = call(
        &app,
        post_json(
            &format!("/api/users/{uid}/activation-token"),
            json!({}),
            Some(&admin),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let token = json["activation_token"].as_str().unwrap().to_string();
    sqlx::query!("update app_user_activation set expires_on = now() at time zone 'UTC' - interval '1 day' where user_id = $1", uid)
        .execute(&pool)
        .await
        .unwrap();
    let (status, _, json) = call(&app, get(&format!("/api/activation/{token}"))).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(json["code"], "not_found");
    let (status, _, json) = call(
        &app,
        post_json(
            &format!("/api/activation/{token}"),
            json!({"password": "nejake-heslo-1"}),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(json["code"], "not_found");
}

/// docs/010: GET /api/me carries `id` + `contact` (null for a fresh user); GET
/// /api/users/{id} serves the owner and any administrator only (403/401/404 otherwise,
/// `removed` users are hidden).
#[sqlx::test(migrations = "./migrations")]
async fn me_and_user_profile_contact(pool: PgPool) {
    seed(&pool).await;
    let uid = add_user(&pool, "fero").await;
    let (app, _dir) = test_app(pool.clone());
    let cookie = login_cookie_as(&app, "fero").await;
    let admin_cookie = login_cookie(&app).await;

    // fresh user: id present, contact null
    let (status, _, json) = call(&app, get_cookie("/api/me", &cookie)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["id"], json!(uid));
    assert_eq!(json["contact"], Value::Null);

    // GET /api/users/{id}: owner 200, admin 200 (any id), other user 403, anon 401, unknown 404
    let (status, _, json) = call(&app, get_cookie(&format!("/api/users/{uid}"), &cookie)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["username"], "fero");
    assert_eq!(json["contact"], Value::Null);
    let (status, _, _) = call(
        &app,
        get_cookie(&format!("/api/users/{uid}"), &admin_cookie),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let other = add_user(&pool, "katka").await;
    let other_cookie = login_cookie_as(&app, "katka").await;
    let (status, _, json) = call(
        &app,
        get_cookie(&format!("/api/users/{uid}"), &other_cookie),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(json["code"], "forbidden");
    let (status, _, _) = call(&app, get(&format!("/api/users/{uid}"))).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _, _) = call(&app, get_cookie("/api/users/9999", &admin_cookie)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // removed users are hidden (404)
    let (status, _, _) = call(
        &app,
        post_json(
            &format!("/api/users/{other}/disable"),
            json!({}),
            Some(&admin_cookie),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = call(
        &app,
        post_json(
            &format!("/api/users/{other}/remove"),
            json!({}),
            Some(&admin_cookie),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = call(
        &app,
        get_cookie(&format!("/api/users/{other}"), &admin_cookie),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

/// docs/010: PUT /api/me updates username + contact in one tx — 422 on invalid username or
/// contact field, 409 when the username is taken by ANOTHER user (nothing changed),
/// upsert of pii_contact (`contact: null` / all-empty deletes the row). A username change
/// does NOT invalidate the session (cookie = user id + password fingerprint).
#[sqlx::test(migrations = "./migrations")]
async fn update_me_username_and_contact(pool: PgPool) {
    seed(&pool).await;
    let uid = add_user(&pool, "fero").await;
    let (app, _dir) = test_app(pool.clone());
    let cookie = login_cookie_as(&app, "fero").await;
    let admin_cookie = login_cookie(&app).await;

    let contact = json!({
        "title_before": "Mgr.", "first_name": "  Fero  ", "middle_name": null,
        "last_name": "Hrach", "title_after": "PhD.", "email": "fero@example.com",
        "phone": "+421900000000"
    });

    // happy path: rename + set contact; response carries the normalized updated me
    let (status, _, json) = call(
        &app,
        put_json(
            "/api/me",
            json!({ "username": "fero.hrach", "contact": contact }),
            Some(&cookie),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["id"], json!(uid));
    assert_eq!(json["username"], "fero.hrach");
    assert_eq!(json["contact"]["first_name"], "Fero"); // trimmed
    assert_eq!(json["contact"]["middle_name"], Value::Null);
    assert_eq!(json["contact"]["email"], "fero@example.com");

    // session still valid; old username no longer logs in, the new one does
    let (status, _, json) = call(&app, get_cookie("/api/me", &cookie)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["username"], "fero.hrach");
    let (status, _, _) = call(
        &app,
        post_json(
            "/api/login",
            json!({"username": "fero", "password_hash": TEST_PASSWORD}),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _, _) = call(
        &app,
        post_json(
            "/api/login",
            json!({"username": "fero.hrach", "password_hash": TEST_PASSWORD}),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // the contact row exists in the DB
    let n: Option<i64> =
        sqlx::query_scalar!("select count(*) from pii_contact where user_id = $1", uid)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(n, Some(1));

    // 409: username taken by ANOTHER user — nothing changed
    let (status, _, json) = call(
        &app,
        put_json(
            "/api/me",
            json!({ "username": "admin", "contact": null }),
            Some(&cookie),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(json["code"], "conflict");
    let (_, _, json) = call(&app, get_cookie("/api/me", &cookie)).await;
    assert_eq!(json["username"], "fero.hrach");
    assert_eq!(json["contact"]["email"], "fero@example.com");

    // keeping the SAME username is fine (no conflict with oneself)
    let (status, _, _) = call(
        &app,
        put_json(
            "/api/me",
            json!({ "username": "fero.hrach", "contact": contact }),
            Some(&cookie),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // 422: bad username / invalid email / too-long phone
    let (status, _, json) = call(
        &app,
        put_json(
            "/api/me",
            json!({ "username": "AB", "contact": null }),
            Some(&cookie),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(json["code"], "validation_failed");
    let (status, _, json) = call(
        &app,
        put_json(
            "/api/me",
            json!({ "username": "fero.hrach", "contact": { "email": "not-an-email" } }),
            Some(&cookie),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(json["message"].as_str().unwrap().contains("contact.email"));
    let long_phone = "1".repeat(33);
    let (status, _, _) = call(
        &app,
        put_json(
            "/api/me",
            json!({ "username": "fero.hrach", "contact": { "phone": long_phone } }),
            Some(&cookie),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    // upsert: a second PUT updates the same row (no duplicate)
    let (status, _, json) = call(
        &app,
        put_json(
            "/api/me",
            json!({ "username": "fero.hrach", "contact": { "email": "novy@example.com", "last_name": "Hrach" } }),
            Some(&cookie),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["contact"]["email"], "novy@example.com");
    assert_eq!(json["contact"]["first_name"], Value::Null);
    let n: Option<i64> =
        sqlx::query_scalar!("select count(*) from pii_contact where user_id = $1", uid)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(n, Some(1));

    // contact: null deletes the row
    let (status, _, json) = call(
        &app,
        put_json(
            "/api/me",
            json!({ "username": "fero.hrach", "contact": null }),
            Some(&cookie),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["contact"], Value::Null);
    let n: Option<i64> =
        sqlx::query_scalar!("select count(*) from pii_contact where user_id = $1", uid)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(n, Some(0));

    // anon → 401
    let (status, _, _) = call(
        &app,
        put_json(
            "/api/me",
            json!({ "username": "x.y", "contact": null }),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // the admin user list carries the contact read-only
    let (status, _, _) = call(
        &app,
        put_json(
            "/api/me",
            json!({ "username": "fero.hrach", "contact": { "first_name": "Fero", "last_name": "Hrach", "email": "fero@example.com" } }),
            Some(&cookie),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, json) = call(&app, get_cookie("/api/users", &admin_cookie)).await;
    assert_eq!(status, StatusCode::OK);
    let row = json
        .as_array()
        .unwrap()
        .iter()
        .find(|u| u["username"] == "fero.hrach")
        .unwrap()
        .clone();
    assert_eq!(row["contact"]["email"], "fero@example.com");
}

/// docs/010: POST /api/users rows accept an optional `contact` (inserted into pii_contact
/// in the same tx; per-row 422 with field `contact.*` on invalid values; all-or-nothing);
/// remove_user deletes the pii_contact row (PII must not linger on a removed user).
#[sqlx::test(migrations = "./migrations")]
async fn user_create_with_contact_and_remove_cleans_pii(pool: PgPool) {
    seed(&pool).await;
    let (app, _dir) = test_app(pool.clone());
    let cookie = login_cookie(&app).await;

    // happy path: contact on one row, none on the other
    let (status, _, json) = call(
        &app,
        post_json(
            "/api/users",
            json!([
                {"username": "anna", "contact": {"first_name": "Anna", "last_name": "Kovac", "email": "anna@example.com"}},
                {"username": "brano"}
            ]),
            Some(&cookie),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let arr = json.as_array().unwrap();
    assert_eq!(arr[0]["contact"]["email"], "anna@example.com");
    assert_eq!(arr[1]["contact"], Value::Null);
    let anna = arr[0]["id"].as_i64().unwrap() as i32;
    let n: Option<i64> =
        sqlx::query_scalar!("select count(*) from pii_contact where user_id = $1", anna)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(n, Some(1));

    // per-row 422 on an invalid contact — nothing created (all-or-nothing)
    let (status, _, json) = call(
        &app,
        post_json(
            "/api/users",
            json!([{"username": "clovek", "contact": {"email": "zle"}}]),
            Some(&cookie),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let errs = json["errors"].as_array().unwrap();
    assert_eq!(errs.len(), 1);
    assert_eq!(errs[0]["row"], 1);
    assert_eq!(errs[0]["field"], "contact.email");
    let n: Option<i64> =
        sqlx::query_scalar!("select count(*) from app_user where username = 'clovek'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(n, Some(0));

    // an all-empty contact creates no pii_contact row
    let (status, _, json) = call(
        &app,
        post_json(
            "/api/users",
            json!([{"username": "dusan", "contact": {"first_name": " ", "email": ""}}]),
            Some(&cookie),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let dusan = json[0]["id"].as_i64().unwrap() as i32;
    assert_eq!(json[0]["contact"], Value::Null);
    let n: Option<i64> =
        sqlx::query_scalar!("select count(*) from pii_contact where user_id = $1", dusan)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(n, Some(0));

    // remove_user deletes the pii_contact row
    let (status, _, _) = call(
        &app,
        post_json(
            &format!("/api/users/{anna}/disable"),
            json!({}),
            Some(&cookie),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = call(
        &app,
        post_json(
            &format!("/api/users/{anna}/remove"),
            json!({}),
            Some(&cookie),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let n: Option<i64> =
        sqlx::query_scalar!("select count(*) from pii_contact where user_id = $1", anna)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(n, Some(0));
}

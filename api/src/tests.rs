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
        "insert into app_user (username, password_hash) values ('admin', $1) returning id",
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

/// Insert a user with TEST_PASSWORD and return its id.
async fn add_user(pool: &PgPool, username: &str) -> i32 {
    let salt = SaltString::generate(&mut OsRng);
    let hash = Argon2::default()
        .hash_password(TEST_PASSWORD.as_bytes(), &salt)
        .unwrap()
        .to_string();
    sqlx::query_scalar!(
        "insert into app_user (username, password_hash) values ($1, $2) returning id",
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
    assert_eq!(json, json!({"username": "admin"}));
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

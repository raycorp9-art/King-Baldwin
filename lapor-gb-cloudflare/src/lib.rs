use serde_json::Value;

#[cfg(target_arch = "wasm32")]
use percent_encoding::percent_decode_str;
#[cfg(target_arch = "wasm32")]
use serde::{Deserialize, Serialize};
#[cfg(target_arch = "wasm32")]
use serde_json::json;
#[cfg(target_arch = "wasm32")]
use worker::{d1::D1Type, Context, D1Database, Env, Error, Method, Request, Response, Result};

#[cfg(target_arch = "wasm32")]
use worker::event;

#[cfg(target_arch = "wasm32")]
const TYPES: &[&str] = &["sb", "qris", "nota", "mitra", "nt"];
#[cfg(target_arch = "wasm32")]
const INSERT_SQL: &str = "INSERT INTO tx (id,type,date,ts,amount,sent,data,updated) \
    VALUES (?,?,?,?,?,?,?,?) \
    ON CONFLICT(id) DO UPDATE SET type=excluded.type,date=excluded.date,ts=excluded.ts,\
    amount=excluded.amount,sent=excluded.sent,data=excluded.data,updated=excluded.updated \
    WHERE excluded.updated >= tx.updated";

#[cfg(target_arch = "wasm32")]
#[derive(Deserialize)]
struct TxInput {
    #[serde(default)]
    id: Value,
    #[serde(default, rename = "type")]
    kind: Value,
    #[serde(default)]
    date: Value,
    #[serde(default)]
    ts: Value,
    #[serde(default)]
    amount: Value,
    #[serde(default)]
    sent: Value,
    #[serde(default)]
    f: Value,
    #[serde(default)]
    u: Value,
}

#[cfg(target_arch = "wasm32")]
struct Tx {
    id: String,
    kind: String,
    date: String,
    ts: f64,
    amount: f64,
    sent: bool,
    data: String,
    updated: f64,
}

#[cfg(target_arch = "wasm32")]
#[derive(Deserialize)]
struct StoredTx {
    id: String,
    #[serde(rename = "type")]
    kind: String,
    date: String,
    ts: f64,
    amount: f64,
    sent: i32,
    data: String,
    updated: f64,
}

#[cfg(target_arch = "wasm32")]
#[event(fetch)]
pub async fn main(mut request: Request, env: Env, _ctx: Context) -> Result<Response> {
    let path = request.path();
    if !path.starts_with("/api/") {
        return json_error("Tidak ditemukan", 404);
    }

    let app_key = match env.secret("APP_KEY") {
        Ok(secret) if !secret.to_string().is_empty() => secret.to_string(),
        _ => return json_error("APP_KEY belum diatur di Cloudflare", 500),
    };
    let received_key = request.headers().get("x-app-key")?.unwrap_or_default();
    if !constant_time_eq(received_key.as_bytes(), app_key.as_bytes()) {
        return json_error("Kunci akses salah", 401);
    }

    let db = match env.d1("DB") {
        Ok(db) => db,
        Err(_) => return json_error("Binding D1 bernama DB belum terpasang", 500),
    };

    match route(&mut request, &path, &db).await {
        Ok(response) => Ok(response),
        Err(error) => {
            worker::console_error!("API request failed: {error}");
            json_error(&format!("Kesalahan server: {error}"), 500)
        }
    }
}

#[cfg(target_arch = "wasm32")]
async fn route(request: &mut Request, path: &str, db: &D1Database) -> Result<Response> {
    match (request.method(), path) {
        (Method::Get, "/api/ping") => json(&json!({ "ok": true }), 200),
        (Method::Get, "/api/tx") => get_transactions(db).await,
        (Method::Post, "/api/tx") => save_transactions(request, db).await,
        (Method::Delete, path) if path.starts_with("/api/tx/") => {
            delete_transaction(path, db).await
        }
        _ => json_error("Tidak ditemukan", 404),
    }
}

#[cfg(target_arch = "wasm32")]
async fn get_transactions(db: &D1Database) -> Result<Response> {
    let rows = db
        .prepare(
            "SELECT id,type,date,ts,amount,sent,data,updated \
             FROM tx ORDER BY ts DESC LIMIT 20000",
        )
        .all()
        .await?
        .results::<StoredTx>()?;

    let transactions = rows
        .into_iter()
        .map(|row| {
            let fields: Value = serde_json::from_str(&row.data)?;
            Ok(json!({
                "id": row.id,
                "type": row.kind,
                "date": row.date,
                "ts": row.ts,
                "amount": row.amount,
                "sent": row.sent != 0,
                "f": fields,
                "u": row.updated
            }))
        })
        .collect::<Result<Vec<_>>>()?;

    json(&transactions, 200)
}

#[cfg(target_arch = "wasm32")]
async fn save_transactions(request: &mut Request, db: &D1Database) -> Result<Response> {
    let body = match request.text().await {
        Ok(body) => body,
        Err(_) => return json_error("Data tidak valid", 400),
    };
    let payload: Value = match serde_json::from_str(&body) {
        Ok(payload) => payload,
        Err(_) => return json_error("Data tidak valid", 400),
    };
    let inputs = match payload {
        Value::Array(inputs) => inputs,
        input => vec![input],
    };

    let rows: Vec<Tx> = inputs
        .into_iter()
        .filter_map(|input| serde_json::from_value::<TxInput>(input).ok())
        .filter_map(normalize_tx)
        .collect();
    if rows.is_empty() {
        return json_error("Data tidak valid", 400);
    }

    for chunk in rows.chunks(50) {
        let mut statements = Vec::with_capacity(chunk.len());
        for row in chunk {
            let id = D1Type::Text(&row.id);
            let kind = D1Type::Text(&row.kind);
            let date = D1Type::Text(&row.date);
            let ts = D1Type::Real(row.ts);
            let amount = D1Type::Real(row.amount);
            let sent = D1Type::Integer(if row.sent { 1 } else { 0 });
            let data = D1Type::Text(&row.data);
            let updated = D1Type::Real(row.updated);
            statements.push(
                db.prepare(INSERT_SQL)
                    .bind_refs([&id, &kind, &date, &ts, &amount, &sent, &data, &updated])?,
            );
        }

        for result in db.batch(statements).await? {
            if !result.success() {
                return Err(Error::RustError(
                    result
                        .error()
                        .unwrap_or_else(|| "D1 batch failed".to_string()),
                ));
            }
        }
    }

    json(&json!({ "ok": true, "saved": rows.len() }), 200)
}

#[cfg(target_arch = "wasm32")]
async fn delete_transaction(path: &str, db: &D1Database) -> Result<Response> {
    let Some(encoded_id) = path.strip_prefix("/api/tx/") else {
        return json_error("Tidak ditemukan", 404);
    };
    let id = match percent_decode_str(encoded_id).decode_utf8() {
        Ok(id) => id,
        Err(_) => return json_error("Data tidak valid", 400),
    };
    db.prepare("DELETE FROM tx WHERE id = ?")
        .bind_refs([&D1Type::Text(id.as_ref())])?
        .run()
        .await?;
    json(&json!({ "ok": true }), 200)
}

#[cfg(target_arch = "wasm32")]
fn normalize_tx(input: TxInput) -> Option<Tx> {
    let id = input.id.as_str()?;
    let kind = input.kind.as_str()?;
    let date = input.date.as_str()?;
    if id.encode_utf16().count() > 64 || !TYPES.contains(&kind) || !valid_date(date) {
        return None;
    }

    let fields = if js_truthy(&input.f) {
        input.f
    } else {
        json!({})
    };
    let data = serde_json::to_string(&fields).ok()?;
    if data.encode_utf16().count() > 20_000 {
        return None;
    }

    let now = js_sys::Date::now();
    Some(Tx {
        id: id.to_string(),
        kind: kind.to_string(),
        date: date.to_string(),
        ts: rounded_or_now(&input.ts, now),
        amount: rounded_or_zero(&input.amount),
        sent: js_truthy(&input.sent),
        data,
        updated: rounded_or_now(&input.u, now),
    })
}

fn valid_date(date: &str) -> bool {
    let bytes = date.as_bytes();
    bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes
            .iter()
            .enumerate()
            .all(|(index, byte)| index == 4 || index == 7 || byte.is_ascii_digit())
}

fn js_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(value) => *value,
        Value::Number(value) => value.as_f64().unwrap_or(0.0) != 0.0,
        Value::String(value) => !value.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

fn js_number(value: &Value) -> Option<f64> {
    match value {
        Value::Null => Some(0.0),
        Value::Bool(value) => Some(if *value { 1.0 } else { 0.0 }),
        Value::Number(value) => value.as_f64(),
        Value::String(value) if value.trim().is_empty() => Some(0.0),
        Value::String(value) => value.trim().parse().ok(),
        Value::Array(_) | Value::Object(_) => None,
    }
}

#[cfg(target_arch = "wasm32")]
fn rounded_or_now(value: &Value, now: f64) -> f64 {
    match js_number(value) {
        Some(number) if number.is_finite() && number != 0.0 => (number + 0.5).floor(),
        _ => now,
    }
}

fn rounded_or_zero(value: &Value) -> f64 {
    match js_number(value) {
        Some(number) if number.is_finite() && number != 0.0 => (number + 0.5).floor(),
        _ => 0.0,
    }
}

fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    let mut difference = left.len() ^ right.len();
    for index in 0..left.len().max(right.len()) {
        difference |= usize::from(
            left.get(index).copied().unwrap_or(0) ^ right.get(index).copied().unwrap_or(0),
        );
    }
    difference == 0
}

#[cfg(target_arch = "wasm32")]
fn json<T: Serialize>(body: &T, status: u16) -> Result<Response> {
    Response::builder()
        .with_status(status)
        .with_header("cache-control", "no-store")?
        .from_json(body)
}

#[cfg(target_arch = "wasm32")]
fn json_error(message: &str, status: u16) -> Result<Response> {
    json(&json!({ "error": message }), status)
}

#[cfg(test)]
mod tests {
    use super::{constant_time_eq, js_truthy, rounded_or_zero, valid_date};
    use serde_json::json;

    #[test]
    fn validates_date_shape() {
        assert!(valid_date("2026-12-02"));
        assert!(!valid_date("2026-2-02"));
        assert!(!valid_date("2026/12/02"));
    }

    #[test]
    fn rounds_like_javascript_math_round() {
        assert_eq!(rounded_or_zero(&json!(1.5)), 2.0);
        assert_eq!(rounded_or_zero(&json!(-1.5)), -1.0);
    }

    #[test]
    fn uses_javascript_truthiness_for_sent_and_fields() {
        assert!(!js_truthy(&json!("")));
        assert!(!js_truthy(&json!(0)));
        assert!(js_truthy(&json!([])));
        assert!(js_truthy(&json!("yes")));
    }

    #[test]
    fn compares_keys_without_early_exit() {
        assert!(constant_time_eq(b"same", b"same"));
        assert!(!constant_time_eq(b"same", b"samf"));
        assert!(!constant_time_eq(b"short", b"longer"));
    }
}

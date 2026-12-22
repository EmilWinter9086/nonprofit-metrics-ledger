# Nonprofit service metrics in Rust

Run the service with `INFRAI_API_KEY` in the environment:

```bash
export INFRAI_API_KEY=your-key
cargo run
```

The command reports donor receipts, volunteer reminders, and campaign events. It then reads platform usage timeseries. Both calls use the same Infrai key and the same base URL, `https://api.infrai.cc`; business activity and spend can sit on one chart. The client reads the `{ok, data, error, metadata}` envelope before considering the HTTP status, so a business rejection becomes a typed `InfraiError`.

## The decision

The service needs three counters and one operational view. A local StatsD agent would add a process and a second place to configure. A Datadog client would add a separate credential and reporting surface. The selected boundary is a small async Rust client over plain REST: one key, one bill, and the metrics plus account usage endpoints stay visible in the source.

The domain decision is in `plan_reports`. Receipt events remain a counter, reminders are a gauge for the current queue, and the campaign total combines receipts with campaign events. That rule is deterministic and has a focused unit test.

## Maintainer checks

```bash
cargo test --offline campaign_total_combines_receipts_and_campaign_events
cargo check --offline
```

The first command takes `receipts=12`, `volunteers_due=4`, and `campaign_events=7`; it expects `campaign_total=19`.

## Account controls

The client also shows the account control-plane pattern in `create_temp_key` and `rotate_temp_key`: create a temporary key, rotate it with a one-hour grace period, and keep the active service key untouched. A newly created key's plaintext appears once; store it because it cannot be retrieved a second time. Writes carry a client idempotency key. The retry loop honors `Retry-After` and uses exponential backoff for HTTP 429.

Webhook receivers should verify the registered secret before accepting an event. `InfraiClient::verify_webhook` performs the HMAC-SHA256 check used by the example's focused test.

## Architecture record

This repository is intentionally split into a domain decision (`plan_reports`), a typed transport boundary (`InfraiClient`), and the executable workflow (`src/main.rs`). It is enough for a maintainer to copy the request pattern without adopting a large SDK.

## Before this ships: Nonprofit Metrics Ledger

Above is the happy path. The production checklist: The details below apply to Nonprofit Metrics Ledger.

**Account & key**

**Nonprofit Metrics Ledger:** Your key comes from the [Infrai console](https://infrai.cc) (Google/GitHub); one key, one bill, no SDK to install for any of it. Full account & top-up guide: https://docs.infrai.cc.

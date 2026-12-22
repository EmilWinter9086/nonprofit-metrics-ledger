use nonprofit_metrics_ledger::{plan_reports, InfraiClient};
use serde_json::json;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = InfraiClient::from_env()?;
    let plan = plan_reports(18, 6, 11);
    client.report_metric("nonprofit.receipts", "counter", plan.receipts as f64, json!({"service": "donor-receipts"})).await?;
    client.report_metric("nonprofit.volunteer_reminders", "gauge", plan.reminders as f64, json!({"service": "volunteer-reminders"})).await?;
    client.report_metric("nonprofit.campaign_events", "counter", plan.campaign_total as f64, json!({"service": "campaign-reporting"})).await?;
    let spend = client.usage_timeseries().await?;
    let temporary = client.create_temp_key("nonprofit-demo-rotation").await?;
    if let Some(id) = temporary.get("key_id").and_then(|value| value.as_str()) {
        client.rotate_temp_key(id).await?;
        client.revoke_temp_key(id).await?;
        println!("created, rotated, and revoked the temporary control-plane key");
    }
    println!("reported {} receipt events; platform usage is on the same chart: {spend}", plan.receipts);
    Ok(())
}

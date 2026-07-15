use std::collections::HashSet;

use moo::{
    etf_manifest::{approved_etf_manifest, missing_approved_etfs},
    MooClient, MooConfig, WatchlistGroupTypeFilter, WatchlistModifyOp,
};

#[tokio::main]
async fn main() {
    if let Err(error) = run().await {
        eprintln!("ETF reconciliation failed: {error}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), moo::MooError> {
    let configured = std::env::var("MOO_ETF_GROUP_NAME").unwrap_or_else(|_| "ETF".into());
    let group = configured.trim();
    if group.is_empty() {
        return Err(moo::MooError::InvalidConfig(
            "MOO_ETF_GROUP_NAME is empty".into(),
        ));
    }
    let client = MooClient::connect(MooConfig::from_env()?).await?;
    client.init_connect().await?;
    let groups = client
        .get_user_security_groups_by_type(WatchlistGroupTypeFilter::Custom)
        .await?;
    let exact = groups.iter().filter(|item| item.name == group).count();
    println!("group_name={group}");
    println!("exact_match_count={exact}");
    if exact != 1 {
        return Err(moo::MooError::InvalidConfig(format!(
            "exact ETF group match count is {exact}; expected 1"
        )));
    }
    let before = client.get_user_securities(group).await?;
    let current: Vec<_> = before.iter().map(|item| item.security.clone()).collect();
    let missing = missing_approved_etfs(&current);
    println!("current_member_count={}", current.len());
    println!("approved_count=25");
    println!("missing_count={}", missing.len());
    println!("already_present_count={}", 25 - missing.len());
    if !missing.is_empty() {
        client
            .modify_user_security(group, WatchlistModifyOp::Add, missing.clone())
            .await?;
    }
    let after = client.get_user_securities(group).await?;
    let final_members: Vec<_> = after.iter().map(|item| item.security.clone()).collect();
    let final_set: HashSet<_> = final_members.iter().cloned().collect();
    let absent: Vec<_> = approved_etf_manifest()
        .into_iter()
        .filter(|security| !final_set.contains(security))
        .map(|security| moo::api::helpers::format_symbol(&security))
        .collect();
    println!("added_count={}", missing.len());
    println!("failed_count={}", absent.len());
    println!("final_member_count={}", final_members.len());
    for security in &final_members {
        println!("member={}", moo::api::helpers::format_symbol(security));
    }
    if !absent.is_empty() {
        return Err(moo::MooError::UnexpectedResponse(format!(
            "approved members absent after mutation: {}",
            absent.join(",")
        )));
    }
    Ok(())
}

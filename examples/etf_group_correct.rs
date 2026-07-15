use moo::{MooClient, MooConfig, Security, WatchlistGroupTypeFilter, WatchlistModifyOp};

#[tokio::main]
async fn main() {
    if let Err(error) = run().await {
        eprintln!("ETF correction failed: {error}");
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
    let genz = Security::new(moo::Market::Us, "GENZ");
    let present = before.iter().any(|item| item.security == genz);
    println!("before_count={}", before.len());
    println!("genz_present_before={present}");
    let delete_count = usize::from(present);
    if present {
        client
            .modify_user_security(group, WatchlistModifyOp::Remove, vec![genz.clone()])
            .await?;
    }
    let after = client.get_user_securities(group).await?;
    println!("delete_mutation_count={delete_count}");
    println!("after_count={}", after.len());
    for item in &after {
        println!(
            "member={}",
            moo::api::helpers::format_symbol(&item.security)
        );
    }
    if after.iter().any(|item| item.security == genz) {
        return Err(moo::MooError::UnexpectedResponse(
            "US.GENZ remains after correction".into(),
        ));
    }
    let missing = moo::etf_manifest::missing_approved_etfs(
        &after
            .iter()
            .map(|item| item.security.clone())
            .collect::<Vec<_>>(),
    );
    if !missing.is_empty() {
        return Err(moo::MooError::UnexpectedResponse(format!(
            "approved members missing: {}",
            missing
                .iter()
                .map(moo::api::helpers::format_symbol)
                .collect::<Vec<_>>()
                .join(",")
        )));
    }
    Ok(())
}

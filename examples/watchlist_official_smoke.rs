use moo::{Market, MooClient, MooConfig, Security, WatchlistGroupFilter};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let group = value(&args, "--group");
    let client = MooClient::connect(MooConfig::from_env()?).await?;
    let init = client.init_connect().await?;
    println!(
        "OpenD={:?} user={:?} conn={:?}",
        init.server_version, init.login_user_id, init.conn_id
    );
    let groups = client
        .get_watchlist_groups(WatchlistGroupFilter::Custom)
        .await?;
    println!(
        "retType=0 retMsg= errCode=0 custom_groups={}",
        groups.groups.len()
    );
    for item in &groups.groups {
        println!("group={} type={:?}", item.name, item.group_type);
    }
    let configured = group
        .as_deref()
        .map(moo::WatchlistGroupName::new)
        .transpose()?;
    let resolved =
        moo::daemon::resolve_watchlist_target_group(&groups.groups, configured.as_ref())?;
    println!(
        "custom_group_count={} resolution_source={:?} resolved_group={}",
        resolved.custom_group_count,
        resolved.source,
        resolved.name.as_str()
    );
    let name = resolved.name;
    reread(&client, name.clone()).await?;
    if let Some(raw) = value(&args, "--add") {
        let security = parse(&raw)?;
        client
            .modify_watchlist(moo::ModifyWatchlistRequest {
                group_name: name.clone(),
                operation: moo::WatchlistModifyOperation::Add,
                symbols: vec![security],
            })
            .await?;
        println!("Qot_ModifyUserSecurity op=1 retType=0 retMsg= errCode=0");
        reread(&client, name.clone()).await?;
    }
    if let Some(raw) = value(&args, "--move-out") {
        let security = parse(&raw)?;
        client
            .modify_watchlist(moo::ModifyWatchlistRequest {
                group_name: name.clone(),
                operation: moo::WatchlistModifyOperation::MoveOut,
                symbols: vec![security],
            })
            .await?;
        println!("Qot_ModifyUserSecurity op=3 retType=0 retMsg= errCode=0");
        reread(&client, name).await?;
    }
    Ok(())
}
fn value(args: &[String], key: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == key).map(|w| w[1].clone())
}
fn parse(raw: &str) -> Result<Security, Box<dyn std::error::Error>> {
    let (_, code) = raw.split_once('.').ok_or("symbol must be US.CODE")?;
    Ok(Security::new(Market::Us, code))
}
async fn reread(client: &MooClient, group: moo::WatchlistGroupName) -> Result<(), moo::MooError> {
    let result = client.get_watchlist_securities(group).await?;
    println!(
        "members={:?}",
        result
            .securities
            .iter()
            .map(|x| moo::api::helpers::format_symbol(&x.security))
            .collect::<Vec<_>>()
    );
    Ok(())
}

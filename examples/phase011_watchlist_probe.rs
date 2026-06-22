use moo::{MooClient, MooConfig};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = MooClient::connect(MooConfig::from_env()?).await?;
    let _ = client.init_connect().await?;

    println!("=== GetUserSecurityGroup probe (proto ID 3222) ===");
    match client.get_user_security_groups().await {
        Ok(groups) => {
            println!("group count: {}", groups.len());
            for group in &groups {
                let utf8_status = if let Some(hex) = &group.raw_name_hex {
                    format!("non-UTF8 (hex: {hex})")
                } else {
                    "UTF-8 OK".to_string()
                };
                println!(
                    "  group: name={:?} type={:?} [{}]",
                    group.name, group.group_type, utf8_status
                );
            }
            if let Some(utf8_group) = groups.iter().find(|g| g.raw_name_hex.is_none()) {
                println!(
                    "\n=== GetUserSecurity probe for group {:?} (proto ID 3213) ===",
                    utf8_group.name
                );
                match client.get_user_securities(&utf8_group.name).await {
                    Ok(items) => {
                        println!("item count: {}", items.len());
                        let us_count = items.iter().filter(|i| i.is_us_market).count();
                        let us_eligible = items
                            .iter()
                            .filter(|i| i.eligible_for_auto_subscribe)
                            .count();
                        let non_us = items.len() - us_count;
                        println!(
                            "  US items: {us_count}, eligible for auto-subscribe: {us_eligible}, non-US: {non_us}"
                        );
                        for item in items.iter().take(5) {
                            println!(
                                "  item: sec={:?} name={:?} us={} eligible={}",
                                item.security,
                                item.name,
                                item.is_us_market,
                                item.eligible_for_auto_subscribe
                            );
                        }
                        if items.len() > 5 {
                            println!("  ... and {} more", items.len() - 5);
                        }
                    }
                    Err(err) => {
                        println!("GetUserSecurity failed: {err}");
                    }
                }
            } else {
                println!("\nNo UTF-8 group names available for GetUserSecurity probe");
            }
        }
        Err(err) => {
            println!("GetUserSecurityGroup failed: {err}");
        }
    }

    println!("\n=== Write disabled check ===");
    let write_enabled = std::env::var("MOO_ENABLE_WATCHLIST_WRITE").as_deref() == Ok("true");
    let test_write = std::env::var("MOO_PHASE011_TEST_WATCHLIST_WRITE").as_deref() == Ok("true");
    if write_enabled && test_write {
        let group_name = std::env::var("MOO_PHASE011_TEST_GROUP").unwrap_or_else(|_| "Test".into());
        println!("Write is enabled (be careful!), test_group={group_name}");
        println!("No actual modify performed");
    } else {
        println!("Watchlist write is disabled (default safe mode)");
    }

    Ok(())
}

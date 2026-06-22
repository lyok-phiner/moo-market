use moo::{MooClient, MooConfig};

fn parse_group_type(s: &str) -> i32 {
    match s.to_ascii_lowercase().as_str() {
        "all" => 3,
        "system" => 2,
        "custom" => 1,
        _ => 3,
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = MooClient::connect(MooConfig::from_env()?).await?;
    let _ = client.init_connect().await?;

    let max_groups: usize = std::env::var("MOO_PHASE012_MAX_GROUPS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(5);
    let group_type_str =
        std::env::var("MOO_PHASE012_GROUP_TYPE").unwrap_or_else(|_| "all".to_string());
    let group_type = parse_group_type(&group_type_str);

    println!("=== Phase 012 Watchlist Group Audit ===");
    println!("config: group_type_val={group_type}, max_groups={max_groups}");
    println!();

    // --- GetUserSecurityGroup audit for all 3 group types ---
    for (gt_val, gt_name) in [(3u32, "All"), (2u32, "System"), (1u32, "Custom")] {
        let request_builder = || {
            use prost::Message;
            let req = moo::opend::watchlist::build_get_user_security_group_request(gt_val as i32);
            req.encode_to_vec()
        };
        println!("--- GetUserSecurityGroup(GroupType::{gt_name}) proto_id=3222 ---");
        match client
            .raw_request_limited(
                moo::OpendRateLimitKey::QuoteGetUserSecurityGroup,
                3222,
                request_builder(),
            )
            .await
        {
            Ok(packet) => {
                use prost::Message;
                match moo::proto::qot_get_user_security_group::Response::decode(packet.body) {
                    Ok(response) => {
                        if response.ret_type != 0 {
                            println!(
                                "  ret_type={}, ret_msg={:?}, err_code={:?}",
                                response.ret_type, response.ret_msg, response.err_code
                            );
                        } else if let Some(s2c) = response.s2c {
                            println!("  groups={}", s2c.group_list.len());
                            for (i, g) in s2c.group_list.iter().enumerate().take(max_groups) {
                                println!(
                                    "  group[{}] name={:?} group_type={}",
                                    i, g.group_name, g.group_type
                                );
                            }
                            if s2c.group_list.len() > max_groups {
                                println!("  ... and {} more", s2c.group_list.len() - max_groups);
                            }
                        } else {
                            println!("  OK: no s2c");
                        }
                    }
                    Err(err) => println!("  DECODE_ERROR: {err}"),
                }
            }
            Err(err) => println!("  TRANSPORT_ERROR: {err}"),
        }
        println!();
    }

    // --- Per-group GetUserSecurity audit ---
    println!("--- GetUserSecurity(3213) per-group audit ---");
    {
        use prost::Message;
        let req = moo::opend::watchlist::build_get_user_security_group_request(group_type);
        let bytes = req.encode_to_vec();
        let packet = client
            .raw_request_limited(
                moo::OpendRateLimitKey::QuoteGetUserSecurityGroup,
                3222,
                bytes,
            )
            .await?;
        let response = moo::proto::qot_get_user_security_group::Response::decode(packet.body)?;
        let groups = response.s2c.map(|s| s.group_list).unwrap_or_default();
        println!("Total groups: {}", groups.len());

        let mut ok_count = 0u32;
        let mut empty_count = 0u32;
        let mut err_count = 0u32;

        for (i, group) in groups.iter().enumerate().take(max_groups) {
            use prost::Message;
            let sec_req = moo::opend::watchlist::build_get_user_security_request(&group.group_name);
            let sec_bytes = sec_req.encode_to_vec();
            print!(
                "group[{}] name={:?} group_type={}",
                i, group.group_name, group.group_type
            );

            match client
                .raw_request_limited(
                    moo::OpendRateLimitKey::QuoteGetUserSecurity,
                    3213,
                    sec_bytes,
                )
                .await
            {
                Ok(packet) => {
                    use prost::Message;
                    match moo::proto::qot_get_user_security::Response::decode(packet.body) {
                        Ok(resp) => {
                            if resp.ret_type != 0 {
                                println!(
                                    " -> ERROR ret_type={} err_code={:?} ret_msg={:?}",
                                    resp.ret_type, resp.err_code, resp.ret_msg
                                );
                                err_count += 1;
                            } else if let Some(s2c) = resp.s2c {
                                let items = &s2c.static_info_list;
                                if items.is_empty() {
                                    println!(" -> EMPTY");
                                    empty_count += 1;
                                } else {
                                    println!(" -> OK items={}", items.len());
                                    ok_count += 1;
                                }
                            } else {
                                println!(" -> OK (no s2c)");
                                empty_count += 1;
                            }
                        }
                        Err(err) => {
                            println!(" -> DECODE_ERROR: {err}");
                            err_count += 1;
                        }
                    }
                }
                Err(err) => {
                    println!(" -> TRANSPORT_ERROR: {err}");
                    err_count += 1;
                }
            }
        }

        println!(
            "\nSummary: OK={ok_count}, EMPTY={empty_count}, ERROR={err_count}, attempted={}",
            max_groups.min(groups.len())
        );
    }

    Ok(())
}

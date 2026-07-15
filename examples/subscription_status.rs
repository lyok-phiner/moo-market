use moo::{MooClient, MooConfig};

#[tokio::main]
async fn main() {
    let config = match MooConfig::from_env() {
        Ok(config) => config,
        Err(error) => {
            eprintln!("{error}");
            return;
        }
    };
    let client = MooClient::connect(config).await;
    match client {
        Ok(client) => {
            if let Err(error) = client.init_connect().await {
                eprintln!("{error}");
                return;
            }
            match client.get_subscription_status().await {
                Ok(status) => {
                    println!("total_used_quota={}", status.total_used_quota);
                    println!("remain_quota={}", status.remain_quota);
                    println!("current_used={}", status.current_connection_used_quota);
                    for entry in status.current_connection {
                        for security in entry.securities {
                            println!(
                                "sub_type={} security={}",
                                entry.sub_type,
                                moo::api::helpers::format_symbol(&security)
                            );
                        }
                    }
                }
                Err(error) => eprintln!("{error}"),
            }
        }
        Err(error) => eprintln!("{error}"),
    }
}

//! Non-TUI watchlist administration tool.
//! Connects to a running daemon via IPC socket.
//!
//! Usage:
//!   watchlist_admin <socket_path> groups
//!   watchlist_admin <socket_path> list
//!   watchlist_admin <socket_path> add <MARKET.CODE>
//!   watchlist_admin <socket_path> delete <MARKET.CODE>
//!   watchlist_admin <socket_path> move-out <MARKET.CODE>

use std::env;

use moo::{
    client::{send_recv, with_ipc_runtime},
    IpcRequest, IpcResponse, JsonIpcCodec, Market, Security, WatchlistGroupFilter,
    WatchlistModifyOperation,
};

const USAGE: &str = "\
watchlist_admin <socket_path> <command>

Commands:
  groups                      List all watchlist groups
  list                        List securities in configured watchlist group
  add <MARKET.CODE>           Add symbol to configured watchlist group
  delete <MARKET.CODE>        Delete symbol from configured watchlist group
  move-out <MARKET.CODE>      Move out symbol from configured watchlist group

Examples:
  watchlist_admin /tmp/moo.sock groups
  watchlist_admin /tmp/moo.sock add US.AAPL
";

fn parse_symbol(raw: &str) -> Result<Security, String> {
    let raw = raw.trim();
    let (market, code) = raw
        .split_once('.')
        .ok_or_else(|| format!("invalid symbol {raw:?}: expected MARKET.CODE (e.g. US.AAPL)"))?;
    let market = match market.to_ascii_uppercase().as_str() {
        "US" => Market::Us,
        "HK" => Market::Hk,
        "CN" => Market::Cn,
        other => return Err(format!("unknown market {other:?}")),
    };
    if code.is_empty()
        || !code
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_'))
    {
        return Err(format!("invalid symbol code {code:?}"));
    }
    Ok(Security::new(market, code))
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 3 {
        eprint!("{USAGE}");
        std::process::exit(1);
    }
    let socket_path = args[1].clone();
    let command = args[2].clone();
    let codec = JsonIpcCodec;

    with_ipc_runtime(|rt| {
        rt.block_on(async move {
            match command.as_str() {
                "groups" => {
                    let req = IpcRequest::GetWatchlistGroupsFromOpend {
                        request_id: Some(1),
                        filter: WatchlistGroupFilter::All,
                    };
                    match send_recv(&socket_path, &codec, req).await {
                        Ok(IpcResponse::WatchlistGroups { groups, .. }) => {
                            println!("Groups ({}):", groups.len());
                            for g in &groups {
                                println!("  {} ({:?})", g.name, g.group_type);
                            }
                        }
                        Ok(other) => eprintln!("unexpected response: {other:?}"),
                        Err(e) => eprintln!("error: {e}"),
                    }
                }
                "list" => {
                    let req = IpcRequest::GetConfiguredWatchlistSecurities {
                        request_id: Some(2),
                    };
                    match send_recv(&socket_path, &codec, req).await {
                        Ok(IpcResponse::WatchlistSecurities {
                            group_name,
                            securities,
                            ..
                        }) => {
                            println!(
                                "Group '{}' securities ({}):",
                                group_name.as_str(),
                                securities.len()
                            );
                            for s in &securities {
                                println!(
                                    "  {}.{} ({:?})",
                                    moo::api::helpers::format_symbol(&s.security),
                                    s.security.code,
                                    s.security_type
                                );
                            }
                        }
                        Ok(IpcResponse::WatchlistError { message, .. }) => {
                            eprintln!("error: {message}")
                        }
                        Ok(other) => eprintln!("unexpected response: {other:?}"),
                        Err(e) => eprintln!("error: {e}"),
                    }
                }
                "add" | "delete" | "move-out" => {
                    if args.len() < 4 {
                        eprintln!("error: {command} requires a symbol argument");
                        std::process::exit(1);
                    }
                    let symbol = match parse_symbol(&args[3]) {
                        Ok(s) => s,
                        Err(e) => {
                            eprintln!("error: {e}");
                            std::process::exit(1);
                        }
                    };
                    let operation = match command.as_str() {
                        "add" => WatchlistModifyOperation::Add,
                        "delete" => WatchlistModifyOperation::Delete,
                        "move-out" => WatchlistModifyOperation::MoveOut,
                        _ => unreachable!(),
                    };
                    let (group_name, membership_version, connection_generation) = match send_recv(
                        &socket_path,
                        &codec,
                        IpcRequest::GetConfiguredWatchlistSecurities {
                            request_id: Some(2),
                        },
                    )
                    .await
                    {
                        Ok(IpcResponse::WatchlistSecurities {
                            group_name,
                            membership_version,
                            connection_generation,
                            ..
                        }) => (group_name, membership_version, connection_generation),
                        Ok(other) => {
                            eprintln!("configured group unavailable: {other:?}");
                            std::process::exit(1);
                        }
                        Err(error) => {
                            eprintln!("error: {error}");
                            std::process::exit(1);
                        }
                    };
                    println!(
                        "Requesting {operation:?} of {} in {}...",
                        moo::api::helpers::format_symbol(&symbol),
                        group_name.as_str()
                    );
                    let req = IpcRequest::ModifyConfiguredWatchlist {
                        request_id: Some(3),
                        mutation_id: 3,
                        base_membership_generation: membership_version,
                        base_connection_generation: connection_generation,
                        group_name,
                        operation,
                        symbols: vec![symbol],
                    };
                    match send_recv(&socket_path, &codec, req).await {
                        Ok(IpcResponse::WatchlistModified {
                            operation: resp_op,
                            symbols,
                            ..
                        }) => {
                            let symbol_str: Vec<String> = symbols
                                .iter()
                                .map(moo::api::helpers::format_symbol)
                                .collect();
                            println!(
                                "SUCCESS: {resp_op:?} of {} completed",
                                symbol_str.join(", ")
                            );
                        }
                        Ok(IpcResponse::WatchlistError { message, .. }) => {
                            eprintln!("error: {message}")
                        }
                        Ok(other) => eprintln!("unexpected response: {other:?}"),
                        Err(e) => eprintln!("error: {e}"),
                    }
                }
                "--help" | "-h" => {
                    print!("{USAGE}");
                }
                other => {
                    eprintln!("error: unknown command {other:?}");
                    std::process::exit(1);
                }
            }
        })
    });
}

use crate::daemon::{DaemonQuoteClient, SnapshotCache};
use moo::{
    api::{GetSnapshotResult, GetSnapshotSource, Security},
    MooError,
};

pub(crate) fn split_cache_hits(
    snapshots: &SnapshotCache,
    securities: Vec<Security>,
) -> (Vec<GetSnapshotResult>, Vec<Security>) {
    let mut results = Vec::new();
    let mut misses = Vec::new();
    for security in securities {
        if let Some(quote) = snapshots.get(&security).cloned() {
            results.push(GetSnapshotResult {
                security,
                quote: Some(quote),
                source: GetSnapshotSource::Cache,
            });
        } else {
            misses.push(security);
        }
    }
    (results, misses)
}

pub(crate) async fn fetch_misses(
    client: &dyn DaemonQuoteClient,
    misses: Vec<Security>,
) -> Result<Vec<GetSnapshotResult>, MooError> {
    let fetched = client.get_basic_quote(misses).await?;
    Ok(fetched
        .into_iter()
        .map(|item| GetSnapshotResult {
            security: item.security,
            quote: item.quote,
            source: GetSnapshotSource::OpenD,
        })
        .collect())
}

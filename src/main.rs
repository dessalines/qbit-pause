use anyhow::Result;
use clap::Parser;
use qbit_rs::{
  Qbit,
  model::{GetTorrentListArg, Torrent, TorrentProperty},
};
use std::time::Duration;
use tokio::time::sleep;
use url::Url;

/// A program to pause torrents that are both above a certain seeding ratio, and have more than a
/// certain number of seeders.
#[derive(Parser, Debug)]
#[command(version, about, long_about = None)]
struct Args {
  /// The url / endpoint of your site.
  #[arg(short, long)]
  endpoint: String,

  /// The API_KEY from your web UI.
  #[arg(short, long)]
  api_key: String,

  /// Pause torrents with >= this seeding ratio.
  #[arg(short, long)]
  ratio: f64,

  /// Pause torrents with >= number of total seeds.
  #[arg(short, long)]
  total_seeds: i64,
}

#[tokio::main]
async fn main() -> Result<()> {
  let args = Args::parse();

  let Args {
    api_key,
    ratio,
    total_seeds,
    endpoint,
  } = args;

  let endpoint_url = Url::parse(&endpoint)?;

  let api = Qbit::builder()
    .endpoint(endpoint_url)
    .api_key(api_key)
    .build();

  // List all torrents
  let torrents = api
    .get_torrent_list(GetTorrentListArg::builder().build())
    .await?;

  // First, start / resume all torrents (so that ones that go below these thresholds get resumed)
  api.start_torrents(hashes(&torrents)).await?;
  println!("Starting: {} torrents", torrents.len());

  // Sleep 30 seconds, so that they have enough time to fetch seeder counts
  println!("Waiting 30s for seeder counts to update...");
  sleep(Duration::from_secs(30)).await;

  // The filters
  let over_ratio = over_x_ratio(torrents, ratio);
  let over_seeds = over_x_seeds(over_ratio, total_seeds, &api).await?;

  // Now stop them
  api.stop_torrents(hashes(&over_seeds)).await?;
  println!("Stopping: {} torrents", over_seeds.len());

  Ok(())
}

/// Filter those that have >= X share ratio.
fn over_x_ratio(torrents: Vec<Torrent>, ratio: f64) -> Vec<Torrent> {
  torrents
    .into_iter()
    .filter(|t| t.ratio.ge(&Some(ratio)))
    .collect()
}

/// Now filter by those that >= X seeders.
async fn over_x_seeds(
  torrents: Vec<Torrent>,
  total_seeds: i64,
  api: &Qbit,
) -> Result<Vec<Torrent>> {
  struct TorrentAndProps {
    torrent: Torrent,
    props: TorrentProperty,
  }

  let mut over_x_seeds = Vec::new();
  for t in &torrents {
    if let Some(hash) = &t.hash {
      let props = api.get_torrent_properties(hash).await?;
      if props.seeds_total >= Some(total_seeds) {
        over_x_seeds.push(TorrentAndProps {
          torrent: t.clone(),
          props,
        });
      }
    }
  }

  // Sort them, and print a line
  over_x_seeds.sort_by_key(|t| t.props.seeds_total);
  let over_x_seeds_torrents = over_x_seeds
    .into_iter()
    .map(|t| {
      println!(
        "{} seeds | {}",
        t.props.seeds_total.unwrap_or(0),
        t.torrent.name.clone().unwrap_or("".to_string())
      );

      t.torrent
    })
    .collect();

  Ok(over_x_seeds_torrents)
}

fn hashes(torrents: &[Torrent]) -> Vec<String> {
  torrents.iter().filter_map(|t| t.hash.clone()).collect()
}

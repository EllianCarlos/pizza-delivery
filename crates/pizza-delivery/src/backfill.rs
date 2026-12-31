//! `pizza-delivery backfill-usage`: reads the saved raw output of past runs
//! again and records corrected usage as new events. The rules are in
//! [`pizza_delivery_core::backfill`].

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result};
use pizza_delivery_core::agents::AdapterKind;
use pizza_delivery_core::backfill::{correction, effective, saved_runs};
use pizza_delivery_core::event::{Actor, EventPayload};
use pizza_delivery_core::routing::RoutingConfig;
use pizza_delivery_core::store::{NewEvent, Store};
use sha2::{Digest, Sha256};

use crate::config::Config;
use crate::sqlite_store::SqliteStore;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub corrected: u32,
    /// Already right, or the output carries no counts.
    pub unchanged: u32,
    /// The saved output is gone, was overwritten, or its agent is not declared.
    pub unreadable: u32,
}

fn adapter_of(routing: &RoutingConfig, agent: &str) -> Option<AdapterKind> {
    routing.agents.get(agent).map(|a| a.adapter).or_else(|| {
        AdapterKind::ALL
            .iter()
            .copied()
            .find(|k| k.definition().name == agent)
    })
}

pub fn backfill(
    store: &mut dyn Store,
    data_dir: &Path,
    routing: &RoutingConfig,
    now_ms: i64,
    new_id: &dyn Fn() -> String,
) -> Result<BTreeMap<String, Tally>> {
    let mut tallies: BTreeMap<String, Tally> = BTreeMap::new();
    for job in store.list_jobs()? {
        let events = store.read_timeline(&job.id)?;
        let current = effective(&events);
        for run in saved_runs(&events) {
            let tally = tallies.entry(run.agent.clone()).or_default();
            let stdout = std::fs::read(data_dir.join(run.raw_path))
                .ok()
                .filter(|bytes| format!("{:x}", Sha256::digest(bytes)) == run.raw_sha256)
                .map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
            let (Some(stdout), Some(kind)) = (stdout, adapter_of(routing, &run.agent)) else {
                tally.unreadable += 1;
                continue;
            };
            let recorded = current.iter().find_map(|e| match &e.payload {
                EventPayload::AgentFinished { usage } if e.id == run.finished.id => Some(usage),
                _ => None,
            });
            let Some(payload) = recorded.and_then(|r| correction(&run, r, kind, &stdout)) else {
                tally.unchanged += 1;
                continue;
            };
            store.append_event(NewEvent {
                id: new_id(),
                job_id: job.id.clone(),
                stage_id: run.finished.stage_id.clone(),
                ts_ms: now_ms,
                actor: Actor::Daemon,
                payload,
            })?;
            tally.corrected += 1;
        }
    }
    Ok(tallies)
}

pub fn run(config: &Config, ledger: &Path, data_dir: &Path) -> Result<()> {
    let mut store = SqliteStore::open(ledger)
        .with_context(|| format!("opening the ledger {}", ledger.display()))?;
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_millis();
    let tallies = backfill(
        &mut store,
        data_dir,
        &config.routing,
        i64::try_from(now_ms)?,
        &|| ulid::Ulid::new().to_string(),
    )?;
    println!(
        "{:<12} {:>9} {:>9} {:>10}",
        "AGENT", "corrected", "unchanged", "unreadable"
    );
    for (agent, t) in tallies {
        println!(
            "{agent:<12} {:>9} {:>9} {:>10}",
            t.corrected, t.unchanged, t.unreadable
        );
    }
    Ok(())
}

mod application;
mod domain;
mod infrastructure;

use std::{collections::HashMap, env, fs};

use anyhow::{Context, Result, bail};

use application::ScrapeService;
use domain::Target;
use infrastructure::{
    chat_notifier::ChatNotifier, claude_summarizer::ClaudeSummarizer,
    console_notifier::ConsoleNotifier, page_client::PageClient,
};

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    let dry_run = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => false,
        ["--dry-run"] => true,
        _ => bail!("사용법: scraper-batch [--dry-run]"),
    };

    let text = fs::read_to_string("targets.toml").context("targets.toml을 읽지 못했습니다")?;
    let mut config: HashMap<String, Vec<Target>> =
        toml::from_str(&text).context("targets.toml 형식이 올바르지 않습니다")?;
    let targets = config.remove("targets").context("targets.toml에 [[targets]]가 없습니다")?;

    let http = reqwest::Client::builder().user_agent("scraper-batch/0.1").build()?;
    let source = PageClient::new(http.clone());
    // ANTHROPIC_API_KEY 환경변수를 읽는다.
    let summarizer = ClaudeSummarizer::new(anthropic::Client::from_env()?);
    if dry_run {
        return ScrapeService::new(source, summarizer, ConsoleNotifier).run(&targets).await;
    }

    let webhook_url = env::var("GOOGLE_CHAT_WEBHOOK_URL")
        .context("환경변수 GOOGLE_CHAT_WEBHOOK_URL이 필요합니다")?;
    ScrapeService::new(source, summarizer, ChatNotifier::new(http, webhook_url)).run(&targets).await
}

use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use chromiumoxide::{Browser, BrowserConfig};
use futures::StreamExt;

use super::parser;
use crate::{
    application::ArticleSource,
    domain::{Article, Source, Target},
};

const TIMEOUT: Duration = Duration::from_secs(30);

pub struct PageClient {
    http: reqwest::Client,
}

impl PageClient {
    pub fn new(http: reqwest::Client) -> Self {
        Self { http }
    }

    async fn fetch_static(&self, url: &str) -> Result<String> {
        let response = self.http.get(url).timeout(TIMEOUT).send().await?;
        Ok(response.error_for_status()?.text().await?)
    }

    async fn fetch_rendered(&self, url: &str, wait_for: &str) -> Result<String> {
        let config = BrowserConfig::builder().build().map_err(|error| anyhow!(error))?;
        let (mut browser, mut handler) =
            Browser::launch(config).await.context("Chrome을 실행하지 못했습니다")?;
        let events = tokio::spawn(async move { while handler.next().await.is_some() {} });

        let html = tokio::time::timeout(TIMEOUT, async {
            let page = browser.new_page(url).await?;
            while page.find_element(wait_for).await.is_err() {
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
            anyhow::Ok(page.content().await?)
        })
        .await;

        // 수집이 실패해도 Chrome 프로세스는 반드시 정리한다.
        if browser.close().await.is_err() {
            browser.kill().await;
        }
        browser.wait().await?;
        events.abort();
        html.with_context(|| format!("'{wait_for}'가 나타나지 않았습니다"))?
    }
}

impl ArticleSource for PageClient {
    async fn collect(&self, target: &Target) -> Result<Vec<Article>> {
        let (html, selectors) = match &target.source {
            Source::Feed => return parser::parse_feed(&self.fetch_static(&target.url).await?),
            Source::Static(selectors) => (self.fetch_static(&target.url).await?, selectors),
            Source::Browser(selectors) => {
                (self.fetch_rendered(&target.url, &selectors.item).await?, selectors)
            }
        };
        parser::parse_html(&html, &target.url, selectors)
    }
}

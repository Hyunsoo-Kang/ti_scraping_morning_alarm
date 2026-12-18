use anyhow::Result;

use crate::{
    application::Notifier,
    domain::{Article, Target},
};

/// `--dry-run`용: 전송하지 않고 화면에 출력한다.
pub struct ConsoleNotifier;

impl Notifier for ConsoleNotifier {
    async fn send(&self, _: &Target, summary: Option<&str>, articles: &[Article]) -> Result<()> {
        if let Some(summary) = summary {
            println!("오늘 요약\n{summary}\n");
        }
        for (index, article) in articles.iter().enumerate() {
            println!(
                "{}. {}\n   {}\n   {}",
                index + 1,
                article.title,
                article.summary,
                article.url
            );
        }
        Ok(())
    }
}

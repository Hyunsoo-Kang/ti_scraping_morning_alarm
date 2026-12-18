use std::time::Duration;

use anyhow::{Result, bail};
use chrono::{Datelike, TimeDelta, Utc};
use serde_json::json;

use crate::{
    application::Notifier,
    domain::{Article, Target},
};

/// 제목, 요약 강조, 분류가 없는 글의 번호에 쓰는 색
const ACCENT: &str = "#4A5BEA";

pub struct ChatNotifier {
    http: reqwest::Client,
    webhook_url: String,
}

impl ChatNotifier {
    pub fn new(http: reqwest::Client, webhook_url: String) -> Self {
        Self { http, webhook_url }
    }
}

impl Notifier for ChatNotifier {
    async fn send(
        &self,
        target: &Target,
        summary: Option<&str>,
        articles: &[Article],
    ) -> Result<()> {
        // 카드 텍스트는 HTML 태그를 해석하므로 외부에서 온 글의 꺾쇠를 바꾼다.
        let escape = |text: &str| text.replace('<', "‹").replace('>', "›");

        // GitHub 러너는 UTC라서 한국 시간으로 바꾼다.
        let today = Utc::now() + TimeDelta::hours(9);
        let weekday = ["월", "화", "수", "목", "금", "토", "일"]
            [today.weekday().num_days_from_monday() as usize];
        // 카드의 header는 글자색을 지원하지 않아 첫 섹션을 제목으로 쓴다.
        let mut sections = vec![json!({ "widgets": [{ "decoratedText": {
            "startIcon": {
                "iconUrl": "https://fonts.gstatic.com/s/e/notoemoji/latest/1f4f0/512.png",
                "imageType": "CIRCLE"
            },
            "text": format!("<font color=\"{ACCENT}\"><b>{}</b></font>", target.name),
            "bottomLabel": format!(
                "{}월 {}일 ({weekday}) · 최신 글 {}건",
                today.month(), today.day(), articles.len()
            )
        }}] })];
        if let Some(summary) = summary {
            // 요약의 **강조**를 색이 있는 굵은 글씨로 바꾼다.
            let text: String = escape(summary)
                .replace('\n', "<br>")
                .split("**")
                .enumerate()
                .map(|(index, part)| match index % 2 {
                    0 => part.to_owned(),
                    _ => format!("<font color=\"{ACCENT}\"><b>{part}</b></font>"),
                })
                .collect();
            sections.push(json!({
                "header": "✨ 오늘 요약",
                "widgets": [{ "textParagraph": { "text": text } }]
            }));
        }

        let mut widgets = Vec::new();
        for (index, article) in articles.iter().enumerate() {
            if index > 0 {
                widgets.push(json!({ "divider": {} }));
            }
            let title = escape(&article.title);
            let mut summary: String = article.summary.chars().take(120).collect();
            if summary.len() < article.summary.len() {
                summary.push('…');
            }
            let summary = escape(&summary);
            let (color, label) = match &article.category {
                Some(category) => (category.color.as_str(), format!(" · {}", category.name)),
                None => (ACCENT, String::new()),
            };
            let mut text = format!(
                "<font color=\"{color}\"><b>{}{label}</b></font><br><b>{title}</b>",
                index + 1
            );
            if !summary.is_empty() {
                text += &format!("<br><font color=\"#6B7280\">{summary}</font>");
            }
            widgets.push(json!({ "decoratedText": {
                "text": text,
                "wrapText": true,
                "onClick": { "openLink": { "url": article.url } }
            }}));
        }

        // 3건만 펼쳐 두고 나머지는 "더보기"로 접는다. 구분선도 위젯 개수에 들어간다.
        sections.push(json!({
            "header": "📌 주요 소식",
            "collapsible": articles.len() > 3,
            "uncollapsibleWidgetsCount": 5,
            "widgets": widgets
        }));

        let message = json!({
            "fallbackText": format!("{} {}건", target.name, articles.len()),
            "cardsV2": [{ "cardId": "articles", "card": {
                "sections": sections
            }}]
        });

        let response = self
            .http
            .post(&self.webhook_url)
            .timeout(Duration::from_secs(30))
            .json(&message)
            .send()
            .await
            // 웹훅 주소에는 비밀 토큰이 있으므로 로그에 남기지 않는다.
            .map_err(reqwest::Error::without_url)?;
        let status = response.status();
        if !status.is_success() {
            bail!("구글 챗 오류 {status}: {}", response.text().await.unwrap_or_default());
        }
        Ok(())
    }
}

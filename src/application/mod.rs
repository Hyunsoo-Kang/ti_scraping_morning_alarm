use anyhow::{Result, bail, ensure};

use crate::domain::{Article, Category, Digest, Target};

pub trait ArticleSource {
    async fn collect(&self, target: &Target) -> Result<Vec<Article>>;
}

pub trait Notifier {
    /// 요약을 만들지 못한 날은 `summary`가 `None`이다.
    async fn send(
        &self,
        target: &Target,
        summary: Option<&str>,
        articles: &[Article],
    ) -> Result<()>;
}

pub trait Summarizer {
    async fn summarize(&self, articles: &[Article]) -> Result<Digest>;
}

pub struct ScrapeService<S, M, N> {
    source: S,
    summarizer: M,
    notifier: N,
}

impl<S: ArticleSource, M: Summarizer, N: Notifier> ScrapeService<S, M, N> {
    pub fn new(source: S, summarizer: M, notifier: N) -> Self {
        Self { source, summarizer, notifier }
    }

    /// 한 대상이 실패해도 나머지는 계속 처리하고, 마지막에 실패를 알린다.
    pub async fn run(&self, targets: &[Target]) -> Result<()> {
        let mut failed = Vec::new();
        for target in targets {
            let result = async {
                let mut articles = self.source.collect(target).await?;
                // 사이트 구조가 바뀐 경우를 정상 종료로 넘기지 않는다.
                ensure!(!articles.is_empty(), "수집된 글이 없습니다");
                ensure!(
                    articles.iter().all(|a| !a.title.is_empty() && !a.url.is_empty()),
                    "제목이나 링크가 빈 글이 있습니다"
                );
                if !target.categories.is_empty() {
                    let matches = |keywords: &[String], text: &str| {
                        let text = text.to_lowercase();
                        keywords.iter().any(|keyword| {
                            let keyword = keyword.to_lowercase();
                            // "AI와"는 찾되 "said"의 ai는 찾지 않도록 영문 단어의 경계를 확인한다.
                            text.match_indices(&keyword).any(|(start, _)| {
                                let before = text[..start].chars().next_back();
                                let after = text[start + keyword.len()..].chars().next();
                                !keyword.is_ascii()
                                    || ![before, after]
                                        .into_iter()
                                        .flatten()
                                        .any(|c| c.is_ascii_alphanumeric())
                            })
                        })
                    };
                    // 고정 분류, 제목 일치, 요약 일치 순으로 찾고 그 순서대로 보낸다.
                    let mut ranked = Vec::new();
                    for mut article in articles {
                        let in_title = |c: &&Category| matches(&c.keywords, &article.title);
                        let in_summary = |c: &&Category| matches(&c.keywords, &article.summary);
                        let categories = || target.categories.iter();
                        let found = categories()
                            .filter(|c| c.pinned)
                            .find(|c| in_title(c) || in_summary(c))
                            .map(|c| (0, c))
                            .or_else(|| categories().find(in_title).map(|c| (1, c)))
                            .or_else(|| categories().find(in_summary).map(|c| (2, c)));
                        if let Some((rank, category)) = found {
                            article.category = Some(category.clone());
                            ranked.push((rank, article));
                        }
                    }
                    ensure!(!ranked.is_empty(), "키워드에 맞는 글이 없습니다");
                    // 안정 정렬이라 같은 순위 안의 최신순은 유지된다.
                    ranked.sort_by_key(|(rank, _)| *rank);
                    articles = ranked.into_iter().map(|(_, article)| article).collect();
                }
                articles.truncate(target.limit);
                // 요약은 부가 정보라서 실패해도 글 목록은 보낸다.
                let summary = match self.summarizer.summarize(&articles).await {
                    Ok(digest) => {
                        for (index, text) in digest.introductions {
                            if let Some(article) = articles.get_mut(index)
                                && article.category.as_ref().is_some_and(|c| c.introduce)
                            {
                                article.summary = text;
                            }
                        }
                        Some(digest.summary)
                    }
                    Err(error) => {
                        eprintln!("[{}] 요약 없이 진행: {error:#}", target.name);
                        None
                    }
                };
                self.notifier.send(target, summary.as_deref(), &articles).await?;
                anyhow::Ok(articles.len())
            }
            .await;
            match result {
                Ok(count) => println!("[{}] {count}건 처리", target.name),
                Err(error) => {
                    eprintln!("[{}] 실패: {error:#}", target.name);
                    failed.push(target.name.as_str());
                }
            }
        }
        if !failed.is_empty() {
            bail!("처리 실패: {}", failed.join(", "));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;
    use crate::domain::Source;

    struct FakeSource;
    impl ArticleSource for FakeSource {
        async fn collect(&self, target: &Target) -> Result<Vec<Article>> {
            let article = |title: &str| Article {
                title: title.into(),
                url: "https://example.com".into(),
                summary: String::new(),
                body: String::new(),
                category: None,
            };
            match target.name.as_str() {
                "error" => bail!("접속 실패"),
                "empty" => Ok(vec![]),
                "keyword" => Ok(vec![
                    Article { summary: "새 ai 모델".into(), ..article("요약에만 있음") },
                    article("he said"),
                    article("AI와 과학자"),
                    article("영국 상원"),
                    article("새 오픈소스 공개"),
                ]),
                "nomatch" => Ok(vec![article("영국 상원")]),
                "blank" => Ok(vec![article("")]),
                _ => Ok(vec![article("1"), article("2"), article("3")]),
            }
        }
    }

    struct FakeSummarizer;
    impl Summarizer for FakeSummarizer {
        async fn summarize(&self, articles: &[Article]) -> Result<Digest> {
            ensure!(articles.len() == 2, "요약 실패");
            Ok(Digest {
                summary: "요약".into(),
                introductions: vec![(0, "소개".into()), (1, "소개".into()), (9, "소개".into())],
            })
        }
    }

    #[derive(Default)]
    struct FakeNotifier(RefCell<Vec<(Option<String>, Vec<String>)>>);
    impl Notifier for FakeNotifier {
        async fn send(
            &self,
            _: &Target,
            summary: Option<&str>,
            articles: &[Article],
        ) -> Result<()> {
            let titles = articles
                .iter()
                .map(|a| match &a.category {
                    Some(category) => format!("{}: {} / {}", category.name, a.title, a.summary),
                    None => a.title.clone(),
                })
                .collect();
            self.0.borrow_mut().push((summary.map(Into::into), titles));
            Ok(())
        }
    }

    #[tokio::test]
    async fn limits_articles_and_continues_after_failures() {
        let targets = ["error", "empty", "blank", "ok"].map(|name| Target {
            name: name.into(),
            url: String::new(),
            limit: 2,
            categories: vec![],
            source: Source::Feed,
        });
        let service = ScrapeService::new(FakeSource, FakeSummarizer, FakeNotifier::default());
        let error = service.run(&targets).await.unwrap_err();
        assert_eq!(error.to_string(), "처리 실패: error, empty, blank");
        let expected = (Some("요약".to_owned()), vec!["1".to_owned(), "2".to_owned()]);
        assert_eq!(*service.notifier.0.borrow(), [expected]);
    }

    #[tokio::test]
    async fn sends_matching_articles_in_priority_order_even_without_summary() {
        let targets = ["keyword", "nomatch"].map(|name| Target {
            name: name.into(),
            url: String::new(),
            limit: 10,
            categories: [("AI", false), ("오픈소스", true)]
                .map(|(name, pinned)| Category {
                    name: name.into(),
                    color: "#000000".into(),
                    pinned,
                    introduce: pinned,
                    keywords: vec![name.into()],
                })
                .into(),
            source: Source::Feed,
        });
        let service = ScrapeService::new(FakeSource, FakeSummarizer, FakeNotifier::default());
        let error = service.run(&targets).await.unwrap_err();
        assert_eq!(error.to_string(), "처리 실패: nomatch");
        // 요약이 실패해도 글 목록은 전송된다.
        let titles = [
            "오픈소스: 새 오픈소스 공개 / ",
            "AI: AI와 과학자 / ",
            "AI: 요약에만 있음 / 새 ai 모델",
        ]
        .map(String::from);
        assert_eq!(*service.notifier.0.borrow(), [(None, titles.to_vec())]);
    }

    #[tokio::test]
    async fn replaces_summary_only_in_introduced_categories() {
        let target = Target {
            name: "keyword".into(),
            url: String::new(),
            limit: 2,
            categories: [("AI", false), ("오픈소스", true)]
                .map(|(name, introduce)| Category {
                    name: name.into(),
                    color: "#000000".into(),
                    pinned: introduce,
                    introduce,
                    keywords: vec![name.into()],
                })
                .into(),
            source: Source::Feed,
        };
        let service = ScrapeService::new(FakeSource, FakeSummarizer, FakeNotifier::default());
        service.run(&[target]).await.unwrap();
        let titles = ["오픈소스: 새 오픈소스 공개 / 소개", "AI: AI와 과학자 / "].map(String::from);
        assert_eq!(*service.notifier.0.borrow(), [(Some("요약".into()), titles.to_vec())]);
    }
}

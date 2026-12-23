//! Sayfa sayfa yüklenen depo listesi.
//!
//! GitHub bir aramada en çok 1000 sonuç verir. "Tümü" rafı bu sınırı yıldız
//! sayısına göre dilimleyerek aşar: 1000 sonuç bitince kalınan yıldız sayısından
//! aşağısı yeniden aranır.

use crate::github::{NetError, Page, Repo, PER_PAGE};
use crate::shelves::is_fit;
use std::collections::HashSet;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub query: String,
    pub sort: &'static str,
    pub page: u32,
}

pub struct Feed {
    query: String,
    sort: &'static str,
    sliced: bool,
    page: u32,
    ceiling: Option<u64>,
    seen: HashSet<String>,
    pub repos: Vec<Arc<Repo>>,
    pub total: Option<u64>,
    pub loading: bool,
    pub done: bool,
    pub error: Option<NetError>,
    /// Kota dolduysa yeniden denenecek an (egui saati).
    pub retry_at: Option<f64>,
}

impl Feed {
    pub fn new(query: String, sort: &'static str, sliced: bool) -> Self {
        Feed {
            query,
            sort,
            sliced,
            page: 1,
            ceiling: None,
            seen: HashSet::new(),
            repos: Vec::new(),
            total: None,
            loading: false,
            done: false,
            error: None,
            retry_at: None,
        }
    }

    /// Önbellekteki ilk sayfayla başlar; kaydırınca ikinci sayfadan sürer.
    pub fn with_first_page(mut self, page: Page) -> Self {
        self.accept(page);
        self
    }

    /// Yalnızca ilk sayfa yüklüyse liste tazesiyle değiştirilebilir.
    pub fn is_first_page(&self) -> bool {
        self.repos.len() <= PER_PAGE && !self.loading
    }

    pub fn wants_more(&self) -> bool {
        !self.loading && !self.done && self.error.is_none()
    }

    pub fn start(&mut self) -> Request {
        self.loading = true;
        self.error = None;
        self.retry_at = None;
        let query = match self.ceiling {
            Some(n) => format!("{} stars:<={n}", self.query),
            None => self.query.clone(),
        };
        Request { query, sort: self.sort, page: self.page }
    }

    pub fn fail(&mut self, e: NetError, now: f64) {
        self.loading = false;
        if e == NetError::NotFound {
            self.done = true;
            return;
        }
        if let NetError::RateLimited(s) = e {
            self.retry_at = Some(now + s as f64);
        }
        self.error = Some(e);
    }

    pub fn accept(&mut self, page: Page) {
        self.loading = false;
        if self.total.is_none() {
            self.total = Some(page.total);
        }
        let empty = page.repos.is_empty();
        let last_stars = page.repos.last().map(|r| r.stars);
        for r in page.repos {
            // Arama sonuçları süzülmez, yalnızca raflar.
            if (self.sort.is_empty() || is_fit(&r)) && self.seen.insert(r.full_name.clone()) {
                self.repos.push(Arc::new(r));
            }
        }
        // Sayfadaki sayıya güvenilmez: GitHub eksik verebilir, hazır listeler süzülmüştür.
        let reached = u64::from(self.page) * PER_PAGE as u64;
        let finished = empty || reached >= page.total;
        if !finished && reached < 1000 {
            self.page += 1;
            return;
        }
        // Pencere bitti: ya liste bitti ya da daha az yıldızlılara geçilecek.
        match last_stars {
            Some(stars) if self.sliced && !finished => {
                // Aynı yıldız sayısında 1000'den çok depo varsa bir alt basamağa in.
                let stuck = self.ceiling == Some(stars);
                if stuck && stars == 0 {
                    self.done = true;
                } else {
                    self.ceiling = Some(if stuck { stars - 1 } else { stars });
                    self.page = 1;
                }
            }
            _ => self.done = true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(range: std::ops::Range<u64>, stars: impl Fn(u64) -> u64) -> Page {
        Page {
            total: 5000,
            repos: range
                .map(|i| Repo { full_name: format!("a/{i}"), stars: stars(i), ..Default::default() })
                .collect(),
        }
    }

    #[test]
    fn goes_past_the_first_thousand() {
        let mut f = Feed::new("language:rust".into(), "stars", true);
        for p in 0..10u64 {
            let r = f.start();
            assert_eq!((r.page, r.query.as_str()), (p as u32 + 1, "language:rust"));
            f.accept(page(p * 100..p * 100 + 100, |i| 5000 - i));
        }
        assert_eq!(f.repos.len(), 1000);
        let r = f.start();
        assert_eq!((r.page, r.query.as_str()), (1, "language:rust stars:<=4001"));
        // Dilimin ilk sonucu öncekinin son sonucudur; iki kez eklenmez.
        f.accept(page(999..1099, |i| 5000 - i));
        assert_eq!(f.repos.len(), 1099);
        assert!(f.wants_more());
    }

    #[test]
    fn steps_down_when_one_star_count_is_too_crowded() {
        let mut f = Feed::new("q".into(), "stars", true);
        for w in 0..2u64 {
            for p in 0..10u64 {
                f.start();
                f.accept(page(w * 1000 + p * 100..w * 1000 + p * 100 + 100, |_| 3));
            }
        }
        assert_eq!(f.start().query, "q stars:<=2");
    }

    #[test]
    fn short_lists_end() {
        let mut f = Feed::new("q".into(), "stars", false);
        f.start();
        f.accept(Page { total: 32, ..page(0..32, |_| 1) });
        assert!(f.done && !f.wants_more());
        // Sayfa eksik geldi diye liste bitmiş sayılmaz.
        let mut f = Feed::new("q".into(), "stars", false);
        f.start();
        f.accept(page(0..97, |_| 1));
        assert!(f.wants_more());
        assert_eq!(f.start().page, 2);
    }
}

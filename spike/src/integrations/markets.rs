use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::clock::epoch;
use crate::draw::Rgba;
use crate::fetch::Fetch;
use crate::inbox::Reply;
use crate::settings::{self, Choice, Field, Kind};
use crate::status::{Action, Glyph, Hero, Integration, Item, Pager, Part, Section, SeriesStyle, Status, Tone};
use crate::zone::{self, civil_from_days};

const INK: Rgba = Rgba(1.0, 1.0, 1.0, 0.95);
const ON_ISLAND: usize = 2;
const FLAT: f64 = 0.05;
const EVERY: Duration = Duration::from_secs(60);
const HISTORY_EVERY: Duration = Duration::from_secs(60 * 60);
const WEEK: i64 = 7;
const WEEKS_BACK: i64 = 51;
const FLOOR_BAR: f32 = 0.15;
const CRYPTO: &str = "Crypto";
const CURRENCIES: &str = "Currencies";
const COINS_URL: &str = "https://api.coingecko.com/api/v3/simple/price";
const PAIRS_URL: &str = "https://economia.awesomeapi.com.br/json/last/";
const COIN_HISTORY_URL: &str = "https://api.coingecko.com/api/v3/coins/";
const PAIR_HISTORY_URL: &str = "https://economia.awesomeapi.com.br/json/daily/";
const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const DEFAULT: [&str; 2] = ["btc", "eur-brl"];

#[derive(Clone, Copy, PartialEq)]
enum Source {
    Coin(&'static str),
    Pair(&'static str, &'static str),
}

struct Asset {
    id: &'static str,
    name: &'static str,
    short: &'static str,
    source: Source,
}

const ASSETS: [Asset; 20] = [
    Asset { id: "btc", name: "Bitcoin", short: "BTC", source: Source::Coin("bitcoin") },
    Asset { id: "eth", name: "Ethereum", short: "ETH", source: Source::Coin("ethereum") },
    Asset { id: "sol", name: "Solana", short: "SOL", source: Source::Coin("solana") },
    Asset { id: "bnb", name: "BNB", short: "BNB", source: Source::Coin("binancecoin") },
    Asset { id: "xrp", name: "XRP", short: "XRP", source: Source::Coin("ripple") },
    Asset { id: "doge", name: "Dogecoin", short: "DOGE", source: Source::Coin("dogecoin") },
    Asset { id: "ada", name: "Cardano", short: "ADA", source: Source::Coin("cardano") },
    Asset { id: "avax", name: "Avalanche", short: "AVAX", source: Source::Coin("avalanche-2") },
    Asset { id: "link", name: "Chainlink", short: "LINK", source: Source::Coin("chainlink") },
    Asset { id: "sui", name: "Sui", short: "SUI", source: Source::Coin("sui") },
    Asset { id: "eur-brl", name: "Euro in reais", short: "EUR/BRL", source: Source::Pair("EUR", "BRL") },
    Asset { id: "usd-brl", name: "Dollar in reais", short: "USD/BRL", source: Source::Pair("USD", "BRL") },
    Asset { id: "gbp-brl", name: "Pound in reais", short: "GBP/BRL", source: Source::Pair("GBP", "BRL") },
    Asset { id: "eur-usd", name: "Euro in dollars", short: "EUR/USD", source: Source::Pair("EUR", "USD") },
    Asset { id: "usd-eur", name: "Dollar in euros", short: "USD/EUR", source: Source::Pair("USD", "EUR") },
    Asset { id: "gbp-usd", name: "Pound in dollars", short: "GBP/USD", source: Source::Pair("GBP", "USD") },
    Asset { id: "gbp-eur", name: "Pound in euros", short: "GBP/EUR", source: Source::Pair("GBP", "EUR") },
    Asset { id: "usd-jpy", name: "Dollar in yen", short: "USD/JPY", source: Source::Pair("USD", "JPY") },
    Asset { id: "usd-cad", name: "Dollar in CAD", short: "USD/CAD", source: Source::Pair("USD", "CAD") },
    Asset { id: "eur-jpy", name: "Euro in yen", short: "EUR/JPY", source: Source::Pair("EUR", "JPY") },
];

const MONEY: [(&str, &str); 3] = [("usd", "US dollars"), ("eur", "Euros"), ("brl", "Reais")];

#[derive(Clone, Copy, PartialEq, Debug)]
struct Quote {
    value: f64,
    change: Option<f64>,
    currency: &'static str,
}

pub struct Markets {
    watch: Vec<&'static str>,
    money: &'static str,
    quotes: HashMap<&'static str, Quote>,
    history: HashMap<&'static str, Vec<(i64, f64)>>,
    back: i64,
    stale: HashSet<&'static str>,
    missing_history: HashSet<&'static str>,
}

impl Markets {
    pub fn new() -> Self {
        Self {
            watch: DEFAULT.to_vec(),
            money: "usd",
            quotes: HashMap::new(),
            history: HashMap::new(),
            back: 0,
            stale: HashSet::new(),
            missing_history: HashSet::new(),
        }
    }

    fn history_url(&self, asset: &Asset) -> String {
        match asset.source {
            Source::Coin(id) => format!("{COIN_HISTORY_URL}{id}/market_chart?vs_currency={}&days=365&interval=daily", self.money),
            Source::Pair(from, to) => format!("{PAIR_HISTORY_URL}{from}-{to}/365"),
        }
    }

    fn symbol(&self, asset: &Asset) -> &'static str {
        match asset.source {
            Source::Coin(_) => currency(self.money),
            Source::Pair(_, to) => currency(&to.to_ascii_lowercase()),
        }
    }

    fn ends(&self, now: i64) -> Vec<i64> {
        let Some(wall) = zone::wall(None, now) else {
            return Vec::new();
        };
        let last = wall.days() - WEEK * self.back;
        let midnight = |day: i64| {
            let (year, month, date) = civil_from_days(day);
            zone::utc(None, year, month, date, 0, 0, 0)
        };
        (last - WEEK..=last).filter_map(|day| midnight(day + 1)).collect()
    }

    fn hero(&self, asset: &Asset, ends: &[i64]) -> Hero {
        let mut closes = match self.history.get(asset.id) {
            Some(points) => closes(points, ends),
            None => vec![None; ends.len()],
        };
        let quote = self.quotes.get(asset.id).filter(|_| self.back == 0);
        if let (Some(last), Some(quote)) = (closes.last_mut(), quote) {
            *last = Some(quote.value);
        }
        let days = closes.get(1..).unwrap_or_default();
        let shown = days.last().copied().flatten();
        let stale = self.back == 0 && self.stale.contains(asset.id);
        let missing_history = self.missing_history.contains(asset.id);
        let value = match shown {
            Some(value) => money(value, self.symbol(asset)),
            None if stale || (self.back > 0 && (missing_history || self.history.contains_key(asset.id))) => "—".into(),
            None => "…".into(),
        };
        let badge = match (closes.first().copied().flatten(), shown) {
            (_, None) if stale => "Price unavailable".into(),
            (_, None) if self.back > 0 && (missing_history || self.history.contains_key(asset.id)) => "No history".into(),
            (_, _) if stale => "Last known".into(),
            (_, _) if missing_history && self.history.contains_key(asset.id) => "Chart out of date".into(),
            (Some(base), Some(last)) if base > 0.0 => movement((last - base) / base * 100.0),
            _ => match quote.and_then(|q| q.change) {
                Some(change) => {
                    let period = match asset.source {
                        Source::Coin(_) => "24h",
                        Source::Pair(..) => "Day",
                    };
                    format!("{period} {}", movement(change))
                }
                None if missing_history => "No history".into(),
                None => String::new(),
            },
        };
        Hero {
            key: asset.id.into(),
            value,
            note: asset.name.into(),
            badge,
            series: heights(days),
            style: SeriesStyle::Bars,
            accent: None,
            clickable: true,
        }
    }

    fn watched(&self) -> impl Iterator<Item = &'static Asset> + '_ {
        self.watch.iter().filter_map(|id| ASSETS.iter().find(|asset| asset.id == *id))
    }

    fn coins_url(&self) -> Option<String> {
        let ids: Vec<&str> = self
            .watched()
            .filter_map(|asset| match asset.source {
                Source::Coin(id) => Some(id),
                Source::Pair(..) => None,
            })
            .collect();
        if ids.is_empty() {
            return None;
        }
        Some(format!("{COINS_URL}?ids={}&vs_currencies={}&include_24hr_change=true", ids.join(","), self.money))
    }

    fn pairs_url(&self) -> Option<String> {
        let pairs: Vec<String> = self
            .watched()
            .filter_map(|asset| match asset.source {
                Source::Pair(from, to) => Some(format!("{from}-{to}")),
                Source::Coin(_) => None,
            })
            .collect();
        if pairs.is_empty() {
            return None;
        }
        Some(format!("{PAIRS_URL}{}", pairs.join(",")))
    }

    fn read_quote(&self, asset: &Asset, body: &Value) -> Option<Quote> {
        let (value, change) = match asset.source {
            Source::Coin(id) => {
                let entry = &body[id];
                (entry[self.money].as_f64()?, entry[format!("{}_24h_change", self.money)].as_f64())
            }
            Source::Pair(from, to) => {
                let entry = &body[format!("{from}{to}")];
                (number(&entry["bid"])?, number(&entry["pctChange"]))
            }
        };
        if value <= 0.0 {
            return None;
        }
        Some(Quote { value, change, currency: self.symbol(asset) })
    }

    fn price(&self, asset: &Asset) -> Option<String> {
        let quote = self.quotes.get(asset.id)?;
        Some(money(quote.value, quote.currency))
    }

    fn page_status(&self, assets: &[&'static Asset]) -> Status {
        let mut parts = vec![Part::Glyph(Glyph::Chart, INK)];
        let mut old = Vec::new();
        for asset in assets {
            if parts.len() > 1 {
                parts.push(Part::Divider);
            }
            parts.push(Part::Detail(asset.short.into()));
            let price = match (self.price(asset), self.quotes.get(asset.id)) {
                (Some(price), _) if self.stale.contains(asset.id) => price,
                (Some(price), Some(quote)) => format!("{price} {}", quote.change.map_or("", arrow)).trim_end().to_string(),
                _ if self.stale.contains(asset.id) => "offline".into(),
                _ => "\u{2026}".to_string(),
            };
            parts.push(Part::Title(price));
            old.push(self.stale.contains(asset.id));
        }
        if parts.len() == 1 {
            parts.push(Part::Title("Pick what to watch".into()));
        }
        let mut status = Status::new(Tone::Calm, parts);
        status.old = old;
        status
    }
}

fn history(source: Source, body: &str) -> Option<Vec<(i64, f64)>> {
    let value: Value = serde_json::from_str(body).ok()?;
    let mut points: Vec<(i64, f64)> = match source {
        Source::Coin(_) => {
            value["prices"].as_array()?.iter().filter_map(|point| Some((point[0].as_f64()? as i64 / 1000, point[1].as_f64()?))).collect()
        }
        Source::Pair(..) => {
            value.as_array()?.iter().filter_map(|day| Some((number(&day["timestamp"])? as i64, number(&day["bid"])?))).collect()
        }
    };
    points.retain(|(at, price)| *at > 0 && *price > 0.0 && price.is_finite());
    if points.is_empty() {
        return None;
    }
    points.sort_by_key(|(at, _)| *at);
    Some(points)
}

fn closes(points: &[(i64, f64)], ends: &[i64]) -> Vec<Option<f64>> {
    ends.iter().map(|end| points.partition_point(|(at, _)| at <= end).checked_sub(1).map(|at| points[at].1)).collect()
}

fn heights(days: &[Option<f64>]) -> Vec<f32> {
    let known: Vec<f64> = days.iter().flatten().copied().collect();
    if known.len() < 2 {
        return Vec::new();
    }
    let low = known.iter().copied().fold(f64::INFINITY, f64::min);
    let high = known.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    days.iter()
        .map(|day| match day {
            None => 0.0,
            Some(_) if high <= low => 1.0,
            Some(value) => FLOOR_BAR + (1.0 - FLOOR_BAR) * ((value - low) / (high - low)) as f32,
        })
        .collect()
}

fn span(first: i64, last: i64, today: i64) -> String {
    let (from_year, from_month, from_day) = civil_from_days(first);
    let (to_year, to_month, to_day) = civil_from_days(last);
    let (this_year, _, _) = civil_from_days(today);
    let year = |year: i32| match year == this_year {
        true => String::new(),
        false => format!(" {year}"),
    };
    let from_name = MONTHS[from_month as usize - 1];
    let to_name = MONTHS[to_month as usize - 1];
    if from_year == to_year && from_month == to_month {
        return format!("{from_day} \u{2013} {to_day} {to_name}{}", year(to_year));
    }
    if from_year == to_year {
        return format!("{from_day} {from_name} \u{2013} {to_day} {to_name}{}", year(to_year));
    }
    format!("{from_day} {from_name}{} \u{2013} {to_day} {to_name}{}", year(from_year), year(to_year))
}

fn number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(n) => n.as_f64(),
        Value::String(text) => text.parse::<f64>().ok().filter(|n| n.is_finite()),
        _ => None,
    }
}

fn currency(code: &str) -> &'static str {
    match code {
        "brl" => "R$",
        "eur" => "\u{20ac}",
        "gbp" => "\u{a3}",
        "jpy" => "\u{a5}",
        "cad" => "CA$",
        _ => "$",
    }
}

fn arrow(change: f64) -> &'static str {
    if change >= FLAT {
        return "\u{25b2}";
    }
    if change <= -FLAT {
        return "\u{25bc}";
    }
    ""
}

fn movement(change: f64) -> String {
    match arrow(change) {
        "" => "no change".to_string(),
        arrow => format!("{arrow} {:.1}%", change.abs()),
    }
}

pub fn money(value: f64, symbol: &str) -> String {
    let decimals = match value.abs() {
        v if v >= 1000.0 => 0,
        v if v >= 1.0 => 2,
        _ => 4,
    };
    let text = format!("{:.*}", decimals, value.abs());
    let (whole, fraction) = text.split_once('.').unwrap_or((&text, ""));
    let brazilian = symbol == "R$";
    let (group, point) = if brazilian { ('.', ',') } else { (',', '.') };
    let mut grouped = String::new();
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index) % 3 == 0 {
            grouped.push(group);
        }
        grouped.push(digit);
    }
    if !fraction.is_empty() {
        grouped.push(point);
        grouped.push_str(fraction);
    }
    let sign = if value < 0.0 { "-" } else { "" };
    let space = if brazilian { " " } else { "" };
    format!("{sign}{symbol}{space}{grouped}")
}

fn choices() -> Vec<Choice> {
    ASSETS
        .iter()
        .map(|asset| {
            let group = match asset.source {
                Source::Coin(_) => CRYPTO,
                Source::Pair(..) => CURRENCIES,
            };
            Choice::new(asset.id, asset.name, group)
        })
        .collect()
}

fn ids() -> Vec<&'static str> {
    ASSETS.iter().map(|asset| asset.id).collect()
}

impl Integration for Markets {
    fn id(&self) -> &str {
        "markets"
    }

    fn title(&self) -> &str {
        "Markets"
    }

    fn summary(&self) -> &str {
        "Crypto prices and exchange rates"
    }

    fn receive(&mut self, _: &str, _: &[u8], reply: Reply, _: Instant) {
        reply.send(json!({ "error": "pick what to watch with settings/markets" }).to_string());
    }

    fn items(&self, _: Instant) -> Vec<Item> {
        if self.watch.is_empty() {
            return vec![Item::row("watch", "Choose what to watch", "Edit list", Some("Add a coin or currency pair.".into()))];
        }
        self.watched()
            .map(|asset| {
                let detail = match self.quotes.get(asset.id) {
                    Some(quote) => {
                        let change = if self.stale.contains(asset.id) {
                            "last known".into()
                        } else {
                            quote.change.map_or_else(String::new, movement)
                        };
                        format!("{} {change}", money(quote.value, quote.currency)).trim_end().to_string()
                    }
                    None if self.stale.contains(asset.id) => "offline".into(),
                    None => "loading".to_string(),
                };
                Item::row(asset.id, asset.name, &detail, None)
            })
            .collect()
    }

    fn sections(&self, now: Instant) -> Vec<Section> {
        if self.watch.is_empty() {
            return vec![Section::Rows(self.items(now))];
        }
        let ends = self.ends(epoch() as i64);
        self.watched().map(|asset| Section::Hero(Box::new(self.hero(asset, &ends)))).collect()
    }

    fn pager(&self, _: Instant) -> Option<Pager> {
        if self.watch.is_empty() {
            return None;
        }
        let today = zone::wall(None, epoch() as i64)?.days();
        let last = today - WEEK * self.back;
        let dates = span(last - WEEK + 1, last, today);
        let (title, detail) = match self.back {
            0 => ("Last 7 days".to_string(), dates),
            _ => (dates, String::new()),
        };
        Some(Pager { title, detail, back: self.back < WEEKS_BACK, forward: self.back > 0, away: self.back > 0, tabs: false })
    }

    fn turn(&mut self, step: i32, _: Instant) {
        if step == 0 {
            self.back = 0;
            return;
        }
        self.back = (self.back - step as i64).clamp(0, WEEKS_BACK);
    }

    fn idle(&self, _: Instant) -> Status {
        if !self.watch.is_empty() && self.stale.len() == self.watch.len() && self.quotes.is_empty() {
            return Status::new(Tone::Calm, vec![Part::Glyph(Glyph::Chart, INK), Part::Detail("prices offline".into())]);
        }
        let first: Vec<&'static Asset> = self.watched().take(ON_ISLAND).collect();
        self.page_status(&first)
    }

    fn pages(&self, now: Instant) -> Vec<Status> {
        if !self.watch.is_empty() && self.stale.len() == self.watch.len() && self.quotes.is_empty() {
            return vec![self.idle(now)];
        }
        let all: Vec<&'static Asset> = self.watched().collect();
        if all.len() <= ON_ISLAND {
            return vec![self.page_status(&all)];
        }
        all.chunks(ON_ISLAND).map(|chunk| self.page_status(chunk)).collect()
    }

    fn header(&self, _: Instant) -> Vec<Part> {
        if self.watched().any(|asset| matches!(asset.source, Source::Coin(_))) {
            return vec![Part::Detail(format!("Crypto in {}", self.money.to_ascii_uppercase()))];
        }
        Vec::new()
    }

    fn list_header(&self, now: Instant, sections: &[Section]) -> Vec<Part> {
        let coin = sections.iter().any(|s| {
            let Section::Hero(hero) = s else { return false };
            let id = hero.key.rsplit('|').next().unwrap_or_default();
            ASSETS.iter().any(|a| a.id == id && matches!(a.source, Source::Coin(_)))
        });
        if coin {
            self.header(now)
        } else {
            Vec::new()
        }
    }

    fn open(&mut self, key: &str, _: Instant) -> Action {
        if key == "watch" {
            return Action::Picker("watch");
        }
        let Some(asset) = ASSETS.iter().find(|asset| asset.id == key) else {
            return Action::None;
        };
        match asset.source {
            Source::Coin(id) => Action::Open(format!("https://www.coingecko.com/en/coins/{id}")),
            Source::Pair(from, to) => Action::Open(format!("https://www.google.com/finance/quote/{from}-{to}")),
        }
    }

    fn wake(&self, _: Instant) -> Option<Duration> {
        None
    }

    fn widget(&self) -> bool {
        true
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = vec![Field::new("watch", "Coins & currencies", Kind::Pick { choices: choices(), many: true })
            .with_description("The taskbar cycles through two prices at a time.")];
        if !self.watched().any(|asset| matches!(asset.source, Source::Coin(_))) {
            return out;
        }
        let money = MONEY.iter().map(|(value, label)| Choice::new(value, label, "")).collect();
        out.push(Field::new("money", "Show crypto in", Kind::Pick { choices: money, many: false }));
        out
    }

    fn settings(&self) -> Value {
        json!({ "watch": self.watch, "money": self.money })
    }

    fn set(&mut self, key: &str, value: &Value) -> Result<(), String> {
        match key {
            "watch" => {
                self.watch = settings::many(&ids(), value)?;
                self.quotes.retain(|id, _| self.watch.contains(id));
                self.history.retain(|id, _| self.watch.contains(id));
                self.stale.retain(|id| self.watch.contains(id));
                self.missing_history.retain(|id| self.watch.contains(id));
                self.back = 0;
            }
            "money" => {
                let money = settings::one(&MONEY.map(|(value, _)| value), value)?;
                if money != self.money {
                    let pair = |id: &&str| ASSETS.iter().any(|a| a.id == *id && matches!(a.source, Source::Pair(..)));
                    self.quotes.retain(|id, _| pair(id));
                    self.history.retain(|id, _| pair(id));
                    self.stale.retain(pair);
                    self.missing_history.retain(pair);
                }
                self.money = money;
            }
            _ => return Err(format!("Markets has no setting \"{key}\"")),
        }
        Ok(())
    }

    fn fetches(&self) -> Vec<Fetch> {
        let prices = [self.coins_url(), self.pairs_url()].into_iter().flatten().map(|url| Fetch { url, every: EVERY });
        let history = self.watched().map(|asset| Fetch { url: self.history_url(asset), every: HISTORY_EVERY });
        prices.chain(history).collect()
    }

    fn fetched(&mut self, url: &str, body: Option<&str>, _: Instant) {
        let found = self.watched().find(|asset| self.history_url(asset) == url);
        if let Some(asset) = found {
            if let Some(points) = body.and_then(|body| history(asset.source, body)) {
                self.history.insert(asset.id, points);
                self.missing_history.remove(asset.id);
            } else {
                self.missing_history.insert(asset.id);
            }
            return;
        }
        let coins = self.coins_url().as_deref() == Some(url);
        if !coins && self.pairs_url().as_deref() != Some(url) {
            return;
        }
        let data = body.and_then(|raw| serde_json::from_str::<Value>(raw).ok());
        let watched: Vec<_> = self.watched().filter(|a| matches!(a.source, Source::Coin(_)) == coins).collect();
        for asset in watched {
            if let Some(quote) = data.as_ref().and_then(|value| self.read_quote(asset, value)) {
                self.quotes.insert(asset.id, quote);
                self.stale.remove(asset.id);
            } else {
                self.stale.insert(asset.id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn money_uses_each_currency_s_own_style() {
        assert_eq!(money(96120.4, "$"), "$96,120");
        assert_eq!(money(512400.0, "R$"), "R$ 512.400");
        assert_eq!(money(6.1234, "R$"), "R$ 6,12");
        assert_eq!(money(1.0832, "\u{20ac}"), "\u{20ac}1.08");
        assert_eq!(money(0.05123, "$"), "$0.0512");
    }

    #[test]
    fn a_move_under_a_tenth_of_a_percent_is_no_change() {
        assert_eq!(movement(0.24), "\u{25b2} 0.2%");
        assert_eq!(movement(-1.5), "\u{25bc} 1.5%");
        assert_eq!(movement(0.02), "no change");
        assert_eq!(arrow(-0.04), "");
    }

    #[test]
    fn one_price_call_per_source_and_one_hourly_history_call_per_asset() {
        let mut markets = Markets::new();
        markets.set("watch", &json!(["btc", "eth", "eur-brl", "usd-brl"])).unwrap();
        let fetches = markets.fetches();
        let urls: Vec<String> = fetches.iter().map(|f| f.url.clone()).collect();
        assert_eq!(
            urls,
            [
                format!("{COINS_URL}?ids=bitcoin,ethereum&vs_currencies=usd&include_24hr_change=true"),
                format!("{PAIRS_URL}EUR-BRL,USD-BRL"),
                format!("{COIN_HISTORY_URL}bitcoin/market_chart?vs_currency=usd&days=365&interval=daily"),
                format!("{COIN_HISTORY_URL}ethereum/market_chart?vs_currency=usd&days=365&interval=daily"),
                format!("{PAIR_HISTORY_URL}EUR-BRL/365"),
                format!("{PAIR_HISTORY_URL}USD-BRL/365"),
            ]
        );
        assert!(fetches[2..].iter().all(|f| f.every == HISTORY_EVERY));
    }

    #[test]
    fn history_reads_both_sources_oldest_first() {
        let coins = history(Source::Coin("bitcoin"), r#"{"prices":[[86400000,10.0],[172800000,12.5]]}"#);
        assert_eq!(coins, Some(vec![(86400, 10.0), (172800, 12.5)]));
        let body = r#"[{"bid":"6.20","timestamp":"300"},{"bid":"6.10","timestamp":"200"},{"bid":"x","timestamp":"100"}]"#;
        assert_eq!(history(Source::Pair("EUR", "BRL"), body), Some(vec![(200, 6.10), (300, 6.20)]));
        assert_eq!(history(Source::Coin("bitcoin"), "oops"), None);
    }

    #[test]
    fn each_day_closes_on_its_last_price_and_a_quiet_day_keeps_the_one_before() {
        let points = [(100, 1.0), (150, 2.0), (300, 3.0)];
        assert_eq!(closes(&points, &[50, 100, 200, 250, 300]), [None, Some(1.0), Some(2.0), Some(2.0), Some(3.0)]);
    }

    #[test]
    fn bars_span_the_week_s_low_to_its_high_above_a_floor() {
        assert_eq!(heights(&[Some(10.0), Some(15.0), Some(20.0)]), [FLOOR_BAR, FLOOR_BAR + (1.0 - FLOOR_BAR) / 2.0, 1.0]);
        assert_eq!(heights(&[None, Some(5.0), Some(5.0)]), [0.0, 1.0, 1.0]);
        assert!(heights(&[None, None, Some(5.0)]).is_empty());
    }

    #[test]
    fn the_shown_week_ends_on_the_live_price_and_moves_from_the_close_before_it() {
        let mut markets = Markets::new();
        let url = markets.history_url(&ASSETS[0]);
        markets.fetched(&url, Some(r#"{"prices":[[1000000,100.0],[2000000,110.0],[3000000,120.0]]}"#), Instant::now());
        let ends = [1000, 2000, 3000];
        let past = markets.hero(&ASSETS[0], &ends);
        assert_eq!((past.value.as_str(), past.badge.as_str()), ("$120.00", "\u{25b2} 20.0%"));
        assert_eq!(past.series.len(), 2);
        let coins = markets.coins_url().unwrap();
        markets.fetched(&coins, Some(r#"{"bitcoin":{"usd":90.0,"usd_24h_change":-1.0}}"#), Instant::now());
        let live = markets.hero(&ASSETS[0], &ends);
        assert_eq!((live.value.as_str(), live.badge.as_str()), ("$90.00", "\u{25bc} 10.0%"));
        markets.turn(-1, Instant::now());
        assert_eq!(markets.hero(&ASSETS[0], &ends).value, "$120.00");
        markets.fetched(&url, Some(r#"{"prices":[]}"#), Instant::now());
        let retained = markets.hero(&ASSETS[0], &ends);
        assert_eq!(retained.value, past.value);
        assert_eq!(retained.series, past.series);
        assert_ne!(retained.badge, past.badge);
    }

    #[test]
    fn pages_step_a_week_back_up_to_a_year_and_rest_on_the_last_7_days() {
        let mut markets = Markets::new();
        markets.turn(1, Instant::now());
        assert_eq!(markets.back, 0);
        for _ in 0..60 {
            markets.turn(-1, Instant::now());
        }
        assert_eq!(markets.back, WEEKS_BACK);
        markets.turn(0, Instant::now());
        assert_eq!(markets.back, 0);
    }

    #[test]
    fn week_names_carry_the_month_once_and_the_year_only_when_it_is_not_this_one() {
        let day = |year, month, date| zone::days_from_civil(year, month, date);
        let today = day(2026, 12, 9);
        assert_eq!(span(day(2026, 12, 3), day(2026, 12, 9), today), "3 \u{2013} 9 Dec");
        assert_eq!(span(day(2026, 11, 26), day(2026, 12, 2), today), "26 Nov \u{2013} 2 Dec");
        assert_eq!(span(day(2025, 12, 29), day(2026, 1, 4), today), "29 Dec 2025 \u{2013} 4 Jan");
        assert_eq!(span(day(2025, 12, 10), day(2025, 12, 16), today), "10 \u{2013} 16 Dec 2025");
    }

    #[test]
    fn price_sources_age_and_recover_independently_and_ignore_old_currencies() {
        let mut markets = Markets::new();
        let coins = markets.coins_url().unwrap();
        markets.fetched(&coins, Some(r#"{"bitcoin":{"usd":96120.7,"usd_24h_change":-1.23}}"#), Instant::now());
        markets.fetched(&markets.pairs_url().unwrap(), Some(r#"{"EURBRL":{"bid":"6.1234","pctChange":"0.25"}}"#), Instant::now());
        let status = markets.idle(Instant::now()).conform();
        let texts: Vec<&Part> = status.parts.iter().filter(|p| matches!(p, Part::Title(_))).collect();
        assert_eq!(texts, [&Part::Title("$96,121 \u{25bc}".into()), &Part::Title("R$ 6,12 \u{25b2}".into())]);
        let at = Instant::now();
        let ends = [100, 200, 300];
        let pairs = markets.pairs_url().unwrap();
        let btc = &ASSETS[0];
        assert!(markets.hero(btc, &ends).badge.starts_with("24h"));
        markets.fetched(&coins, None, at);
        markets.fetched(&pairs, Some(r#"{"EURBRL":{"bid":"6.2"}}"#), at);
        let mixed = markets.idle(at).conform();
        assert!(mixed.is_old(0));
        assert!(!mixed.is_old(1));
        assert_eq!(markets.hero(btc, &ends).value, "$96,121");
        assert_eq!(markets.hero(btc, &ends).badge, "Last known");
        markets.fetched(&pairs, Some(r#"{"EURBRL":{"bid":"NaN"}}"#), at);
        assert!(markets.idle(at).is_old(1));
        markets.fetched(&coins, Some(r#"{"bitcoin":{"usd":101.0}}"#), at);
        assert!(!markets.idle(at).is_old(0));
        assert!(markets.idle(at).is_old(1));
        assert!(markets.hero(btc, &ends).badge.is_empty(), "no reported change is different from a flat price");
        markets.set("money", &json!("eur")).unwrap();
        markets.fetched(&coins, Some(r#"{"bitcoin":{"usd":102.0,"eur":93.0}}"#), at);
        assert!(markets.price(btc).is_none());
        assert!(markets.idle(at).is_old(1));
        markets.set("watch", &json!([])).unwrap();
        assert!(markets.fetches().is_empty());
        assert_eq!(markets.open(&markets.items(at)[0].key, at), Action::Picker("watch"));
    }

    #[test]
    fn watching_more_than_two_assets_alternates_pages() {
        let mut markets = Markets::new();
        markets.set("watch", &json!(["btc", "eth", "sol", "eur-brl"])).unwrap();
        assert_eq!(markets.pages(Instant::now()).len(), 2);
    }

    #[test]
    fn shows_crypto_currency_only_when_coins_are_watched() {
        let mut markets = Markets::new();
        let with_btc: Vec<String> = markets.fields().into_iter().map(|f| f.key).collect();
        assert_eq!(with_btc, ["watch", "money"]);
        assert_eq!(markets.header(Instant::now()), [Part::Detail("Crypto in USD".into())]);
        markets.set("money", &json!("brl")).unwrap();
        assert_eq!(markets.header(Instant::now()), [Part::Detail("Crypto in BRL".into())]);
        let now = Instant::now();
        let mixed = markets.sections(now);
        assert_eq!(markets.list_header(now, &mixed[..1]), markets.header(now));
        assert!(markets.list_header(now, &mixed[1..]).is_empty());
        markets.set("watch", &json!(["eur-brl", "usd-brl"])).unwrap();
        let forex_only: Vec<String> = markets.fields().into_iter().map(|f| f.key).collect();
        assert_eq!(forex_only, ["watch"]);
        assert!(markets.header(Instant::now()).is_empty());
    }
}

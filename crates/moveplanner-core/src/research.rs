use std::collections::HashSet;

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use url::Url;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Brief {
    name: String,
    origin: String,
    destination: String,
    scope: String,
    pickup_not_before: Option<NaiveDate>,
    delivery_not_after: Option<NaiveDate>,
    max_total_cents: Option<u64>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    url: String,
    checked_on: NaiveDate,
    note: String,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CoverageStatus {
    Checked,
    AwaitingQuote,
    OutOfScope,
    Blocked,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Coverage {
    source: Evidence,
    status: CoverageStatus,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    FullService,
    Container,
    Freight,
    Parcel,
    Diy,
}

#[derive(Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Carrier,
    Broker,
    Retailer,
    Unknown,
}

#[derive(Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QuoteKind {
    WrittenBinding,
    WrittenNonbinding,
    Estimate,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Costs {
    transport: Option<u64>,
    services: Option<u64>,
    fees: Option<u64>,
    valuation: Option<u64>,
    tax: Option<u64>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Quote {
    kind: QuoteKind,
    source: Evidence,
    scope_confirmed: bool,
    valid_through: Option<NaiveDate>,
    pickup_on: Option<NaiveDate>,
    delivery_by: Option<NaiveDate>,
    currency: String,
    costs: Costs,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Provider {
    id: String,
    name: String,
    mode: Mode,
    role: Role,
    source: Evidence,
    service_verified: bool,
    quote: Option<Quote>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResearchCase {
    brief: Brief,
    coverage: Vec<Coverage>,
    providers: Vec<Provider>,
}

#[derive(Serialize)]
struct Evaluation {
    provider: Provider,
    total_cents: Option<u64>,
    reasons: Vec<String>,
}

#[derive(Serialize)]
pub struct Comparison {
    as_of: NaiveDate,
    brief: Brief,
    coverage: Vec<Coverage>,
    ranked: Vec<Evaluation>,
    pending: Vec<Evaluation>,
}

impl Evidence {
    fn validate(&self) -> Result<(), String> {
        let url = Url::parse(&self.url).map_err(|_| "Evidence needs an HTTP(S) URL")?;
        if !matches!(url.scheme(), "http" | "https")
            || url.host_str().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
            || self.note.trim().is_empty()
        {
            return Err("Evidence needs an HTTP(S) URL without credentials and a note".into());
        }
        Ok(())
    }
}

impl Costs {
    fn total(&self, reasons: &mut Vec<String>) -> Option<u64> {
        let mut total = Some(0_u64);
        for (label, cost) in [
            ("transport", self.transport),
            ("services", self.services),
            ("fees", self.fees),
            ("valuation", self.valuation),
            ("tax", self.tax),
        ] {
            if cost.is_none() {
                reasons.push(format!("Missing {label}"));
            }
            total = total
                .zip(cost)
                .and_then(|(sum, line)| sum.checked_add(line));
        }
        if total.is_some_and(|value| value > 9_007_199_254_740_991)
            || (total.is_none() && !reasons.iter().any(|reason| reason.starts_with("Missing ")))
        {
            reasons.push("Quote total exceeds the supported range".into());
            return None;
        }
        total
    }
}

impl Quote {
    fn evaluate(&self, brief: &Brief, as_of: NaiveDate, reasons: &mut Vec<String>) -> Option<u64> {
        if self.kind == QuoteKind::Estimate {
            reasons.push("Only an estimate, no written quote".into());
        }
        if !self.scope_confirmed {
            reasons.push("Quote scope is not confirmed".into());
        }
        if self.source.checked_on > as_of {
            reasons.push("Quote evidence is dated in the future".into());
        }
        match self.valid_through {
            None => reasons.push("Quote expiration is unknown".into()),
            Some(date) if date < as_of => reasons.push("Quote expired".into()),
            Some(_) => (),
        }
        match (self.pickup_on, self.delivery_by) {
            (Some(pickup), Some(delivery)) => {
                if pickup < as_of || delivery < pickup {
                    reasons.push("Pickup and delivery window is invalid".into());
                }
                if brief.pickup_not_before.is_some_and(|date| pickup < date) {
                    reasons.push("Pickup is earlier than requested".into());
                }
                if brief.delivery_not_after.is_some_and(|date| delivery > date) {
                    reasons.push("Delivery is later than requested".into());
                }
            }
            _ => reasons.push("Pickup or delivery date is unknown".into()),
        }
        let total = self.costs.total(reasons);
        if self.currency != "USD" {
            reasons.push("Quote is not in USD".into());
            return None;
        }
        if total
            .zip(brief.max_total_cents)
            .is_some_and(|(cost, max)| cost > max)
        {
            reasons.push("Above budget".into());
        }
        total
    }
}

impl ResearchCase {
    pub fn compare(self, as_of: NaiveDate) -> Result<Comparison, String> {
        let brief = self.brief;
        if [&brief.name, &brief.origin, &brief.destination, &brief.scope]
            .iter()
            .any(|value| value.trim().is_empty())
        {
            return Err(
                "Fill in the case name, route, and scope before comparing providers".into(),
            );
        }
        if brief
            .pickup_not_before
            .zip(brief.delivery_not_after)
            .is_some_and(|(start, end)| start > end)
        {
            return Err("The earliest pickup is after the delivery deadline".into());
        }
        for visit in &self.coverage {
            visit.source.validate()?;
            if visit.source.checked_on > as_of {
                return Err("Search coverage includes a future check date".into());
            }
        }
        let mut ranked = Vec::new();
        let mut pending = Vec::new();
        let mut provider_ids = HashSet::new();
        for provider in self.providers {
            if provider.id.is_empty()
                || !provider
                    .id
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
                || !provider_ids.insert(provider.id.clone())
                || provider.name.trim().is_empty()
            {
                return Err(format!(
                    "Missing, invalid, or duplicate provider identity: {}",
                    provider.id
                ));
            }
            provider.source.validate()?;
            let mut reasons = Vec::new();
            if !provider.service_verified || provider.role == Role::Unknown {
                reasons.push("Provider role or service coverage is unverified".into());
            }
            if provider.source.checked_on > as_of {
                reasons.push("Provider evidence is dated in the future".into());
            }
            let total_cents = if let Some(quote) = &provider.quote {
                quote.source.validate()?;
                quote.evaluate(&brief, as_of, &mut reasons)
            } else {
                reasons.push("No quote received".into());
                None
            };
            let row = Evaluation {
                provider,
                total_cents,
                reasons,
            };
            if row.reasons.is_empty() {
                ranked.push(row);
            } else {
                pending.push(row);
            }
        }
        ranked.sort_by(|left, right| {
            left.total_cents
                .cmp(&right.total_cents)
                .then_with(|| left.provider.id.cmp(&right.provider.id))
        });
        Ok(Comparison {
            as_of,
            brief,
            coverage: self.coverage,
            ranked,
            pending,
        })
    }
}

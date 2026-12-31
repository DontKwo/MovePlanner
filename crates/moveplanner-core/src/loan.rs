use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PurchaseQuote {
    pub price_usd: f64,
    pub tax_frac: f64,
    pub doc_fee_usd: f64,
    pub registration_usd: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LoanAnalysisRequest {
    pub quote: PurchaseQuote,
    pub down_payment_usd: f64,
    pub apr: f64,
    pub months: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LoanAnalysisResult {
    pub out_the_door_usd: f64,
    pub financed_usd: f64,
    pub monthly_payment_usd: f64,
    pub total_interest_usd: f64,
    pub total_paid_usd: f64,
}

pub fn calc_monthly_payment(principal_usd: f64, apr: f64, months: u32) -> f64 {
    if months == 0 || principal_usd <= 0.0 {
        return 0.0;
    }
    let rate = apr / 12.0;
    if rate <= 0.0 {
        return principal_usd / f64::from(months);
    }
    let factor = (1.0 + rate).powi(months as i32);
    principal_usd * (rate * factor) / (factor - 1.0)
}

impl PurchaseQuote {
    pub fn out_the_door_usd(&self) -> f64 {
        self.price_usd * (1.0 + self.tax_frac) + self.doc_fee_usd + self.registration_usd
    }

    pub fn financed_usd(&self, down_payment_usd: f64) -> f64 {
        (self.out_the_door_usd() - down_payment_usd).max(0.0)
    }

    pub fn analyze(&self, down_payment_usd: f64, apr: f64, months: u32) -> LoanAnalysisResult {
        let out_the_door_usd = self.out_the_door_usd();
        let financed_usd = self.financed_usd(down_payment_usd);
        let monthly_payment_usd = calc_monthly_payment(financed_usd, apr, months);
        let total_paid_financed = monthly_payment_usd * f64::from(months);
        let total_interest_usd = (total_paid_financed - financed_usd).max(0.0);
        let total_paid_usd = down_payment_usd.min(out_the_door_usd) + total_paid_financed;
        LoanAnalysisResult {
            out_the_door_usd,
            financed_usd,
            monthly_payment_usd,
            total_interest_usd,
            total_paid_usd,
        }
    }
}

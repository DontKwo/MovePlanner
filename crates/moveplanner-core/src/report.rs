use crate::solver::{PlanResult, SensitivityRow, SolveOutput, WinnerSelection};

fn escape_html(raw: &str) -> String {
    raw.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

pub fn format_usd(amount_usd: f64) -> String {
    let rounded = amount_usd.round() as i64;
    let abs = rounded.unsigned_abs();
    let s = abs.to_string();
    let mut with_commas = String::with_capacity(s.len() + s.len() / 3);
    for (idx, ch) in s.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            with_commas.push(',');
        }
        with_commas.push(ch);
    }
    let formatted: String = with_commas.chars().rev().collect();
    if rounded < 0 {
        format!("-${formatted}")
    } else {
        format!("${formatted}")
    }
}

pub fn cost_category(key: &str) -> &'static str {
    if matches!(
        key,
        "snow on the road (preference)"
            | "chaining (preference)"
            | "snow exposure (high-elevation miles)"
            | "route hassle"
    ) {
        "preference penalty (not cash)"
    } else if key.ends_with("breakdown risk")
        || matches!(
            key,
            "weather delay (expected)"
                | "car-less days (rideshare)"
                | "container destination fallback (expected)"
                | "staging refusal fallback (expected)"
        )
    {
        "expected risk cost"
    } else if key.contains("sold at origin") || key.contains("bought at origin") {
        "car sale/purchase difference"
    } else if key == "furniture replacement net" {
        "furniture (replace minus resale)"
    } else {
        "cash out of pocket"
    }
}

fn plan_markdown_block(plan: &PlanResult, lines: &mut Vec<String>) {
    lines.push(format!("**{}**", plan.label));
    lines.push(String::new());
    lines.push(format!(
        "- Total: {} | travel days: {} | drive hours: {:.1} | arrive {} | cargo by {} | cars arrive: {}",
        format_usd(plan.total_usd),
        plan.days,
        plan.drive_h,
        plan.arrive,
        plan.cargo_arrive,
        plan.car_note
    ));
    lines.push(format!("- Gathering: {}", plan.staging_note));
    lines.push(format!(
        "- Cargo with margin: {:.0} cu ft, {:.0} lb | furniture taken: {} | effort points: {:.1}",
        plan.cargo_cuft,
        plan.cargo_lb,
        if plan.take_furniture.is_empty() {
            "none".into()
        } else {
            plan.take_furniture.join(", ")
        },
        plan.effort
    ));
    if !plan.flags.is_empty() {
        lines.push(format!("- Flags: {}", plan.flags.join("; ")));
    }
    lines.push(String::new());
    lines.push("| Cost line | Category | USD |".into());
    lines.push("|---|---|---:|".into());
    let mut sorted_costs: Vec<(&String, &f64)> = plan.cost_lines.iter().collect();
    sorted_costs.sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()));
    for (k, v) in sorted_costs {
        if v.abs() >= 0.5 {
            lines.push(format!("| {k} | {} | {} |", cost_category(k), format_usd(*v)));
        }
    }
    lines.push(String::new());
}

pub fn build_markdown_report(
    scenario_name: &str,
    solve_out: &SolveOutput,
    selection: &WinnerSelection,
    sensitivity: &[SensitivityRow],
) -> String {
    let mut lines = vec![format!("# MovePlanner Report: {scenario_name}"), String::new()];
    lines.push("## Recommended plan".into());
    if let Some(win) = &selection.winner {
        lines.push(format!(
            "Range across optimistic and pessimistic bounds: {} to {}.",
            format_usd(selection.range_lo_usd),
            format_usd(selection.range_hi_usd)
        ));
        lines.push(String::new());
        plan_markdown_block(win, &mut lines);
    } else {
        lines.push("No feasible plan satisfies all constraints.".into());
        lines.push(String::new());
    }

    lines.push("## Top feasible plans".into());
    lines.push("| # | Plan | Total | Days | Effort | Flags |".into());
    lines.push("|---:|---|---:|---:|---:|---|".into());
    for (idx, p) in solve_out.plans.iter().take(25).enumerate() {
        lines.push(format!(
            "| {} | {} | {} | {} | {:.1} | {} |",
            idx + 1,
            p.label,
            format_usd(p.total_usd),
            p.days,
            p.effort,
            p.flags.join("; ")
        ));
    }
    lines.push(String::new());

    lines.push("## Rejected combinations".into());
    lines.push(format!(
        "{} feasible of {} evaluated ({} vehicle configs).",
        solve_out.n_feasible, solve_out.n_eval, solve_out.n_configs
    ));
    lines.push(String::new());
    lines.push("| Reason | Count | Example |".into());
    lines.push("|---|---:|---|".into());
    for rej in &solve_out.rejected {
        let ex = rej.examples.first().map(String::as_str).unwrap_or("");
        lines.push(format!("| {} | {} | {ex} |", rej.reason, rej.count));
    }
    lines.push(String::new());

    if !sensitivity.is_empty() {
        lines.push("## Sensitivity (one input group at a time)".into());
        lines.push("| Case | Winner | Total | Winner changed? |".into());
        lines.push("|---|---|---:|---|".into());
        for row in sensitivity {
            let total = row.total_usd.map_or_else(|| "-".into(), format_usd);
            let win = row.winner_label.as_deref().unwrap_or("-");
            lines.push(format!(
                "| {} | {win} | {total} | {} |",
                row.case_name,
                if row.changed { "YES" } else { "no" }
            ));
        }
        lines.push(String::new());
    }

    lines.join("\n")
}

pub fn render_tornado_svg(rows: &[SensitivityRow], light_mode: bool) -> String {
    let width = 760.0_f64;
    let row_h = 30.0_f64;
    let top_pad = 42.0_f64;
    let height = top_pad + (rows.len().max(1) as f64) * row_h + 24.0;
    let max_delta = rows
        .iter()
        .map(|r| r.delta_usd.abs())
        .fold(100.0_f64, f64::max);
    let mid_x = 460.0_f64;
    let span = 240.0_f64;
    let (bg, fg, muted, pos_fill, neg_fill, grid) = if light_mode {
        ("#f6f8fa", "#14181f", "#556070", "#d14343", "#1d7a5a", "#d0d7de")
    } else {
        ("#11161f", "#eef2f6", "#9aa5b5", "#f06464", "#34c38f", "#263042")
    };

    let mut out = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}" role="img" aria-label="Sensitivity tornado chart">"#
    );
    out.push_str(&format!(
        r#"<rect width="{width}" height="{height}" rx="8" fill="{bg}"/>"#
    ));
    out.push_str(&format!(
        r#"<line x1="{mid_x}" y1="24" x2="{mid_x}" y2="{}" stroke="{grid}" stroke-width="1.5"/>"#,
        height - 14.0
    ));
    out.push_str(&format!(
        r#"<text x="16" y="24" fill="{fg}" font-size="13" font-weight="600" font-family="system-ui,sans-serif">One-at-a-Time Cost Sensitivity</text>"#
    ));

    for (idx, row) in rows.iter().enumerate() {
        let y = top_pad + (idx as f64) * row_h;
        let bar_w = (row.delta_usd.abs() / max_delta * span).max(2.0);
        let x = if row.delta_usd >= 0.0 { mid_x } else { mid_x - bar_w };
        let fill = if row.delta_usd >= 0.0 { pos_fill } else { neg_fill };
        out.push_str(&format!(
            r#"<text x="16" y="{:.1}" fill="{fg}" font-size="12" font-family="system-ui,sans-serif">{}</text>"#,
            y + 15.0,
            escape_html(&row.case_name)
        ));
        out.push_str(&format!(
            r#"<rect x="{x:.1}" y="{:.1}" width="{bar_w:.1}" height="18" rx="4" fill="{fill}"/>"#,
            y + 2.0
        ));
        let delta_label = if row.delta_usd >= 0.0 {
            format!("+{}", format_usd(row.delta_usd))
        } else {
            format_usd(row.delta_usd)
        };
        let tx = if row.delta_usd >= 0.0 {
            x + bar_w + 6.0
        } else {
            x - 6.0
        };
        let anchor = if row.delta_usd >= 0.0 { "start" } else { "end" };
        out.push_str(&format!(
            r#"<text x="{tx:.1}" y="{:.1}" fill="{muted}" text-anchor="{anchor}" font-size="11" font-family="monospace">{delta_label}</text>"#,
            y + 15.0
        ));
    }
    out.push_str("</svg>");
    out
}

pub fn build_html_report(
    scenario_name: &str,
    solve_out: &SolveOutput,
    selection: &WinnerSelection,
    sensitivity: &[SensitivityRow],
) -> String {
    let win_html = match &selection.winner {
        Some(win) => format!(
            "<p><strong>{}</strong> | Total {} ({} days, {:.1} drive h, effort {:.1})</p>",
            escape_html(&win.label),
            escape_html(&format_usd(win.total_usd)),
            win.days,
            win.drive_h,
            win.effort
        ),
        None => "<p>No feasible plan satisfies all constraints.</p>".into(),
    };
    let mut rows_html = String::new();
    for (idx, p) in solve_out.plans.iter().take(25).enumerate() {
        rows_html.push_str(&format!(
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{:.1}</td></tr>",
            idx + 1,
            escape_html(&p.label),
            escape_html(&format_usd(p.total_usd)),
            p.days,
            p.effort
        ));
    }
    let svg = render_tornado_svg(sensitivity, false);
    format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>{}</title><style>body{{font-family:system-ui,sans-serif;max-width:960px;margin:2rem auto;padding:0 1rem;background:#0f141c;color:#eef2f6}}table{{width:100%;border-collapse:collapse;margin-top:1rem}}th,td{{padding:8px;border-bottom:1px solid #263042;text-align:left}}</style></head><body><h1>MovePlanner: {}</h1><h2>Recommended Plan</h2>{win_html}<h2>Sensitivity</h2>{svg}<h2>Top Plans</h2><table><thead><tr><th>#</th><th>Plan</th><th>Total</th><th>Days</th><th>Effort</th></tr></thead><tbody>{rows_html}</tbody></table></body></html>",
        escape_html(scenario_name),
        escape_html(scenario_name)
    )
}

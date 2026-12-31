import { describe, expect, it } from "vitest";
import { formatFateLabel, formatMoney } from "./PlansPanel";

describe("MovePlanner UI formatting", () => {
  it("formats currency values with commas and leading minus sign", () => {
    expect(formatMoney(3943.33)).toBe("$3,943");
    expect(formatMoney(-425.7)).toBe("-$426");
    expect(formatMoney(0)).toBe("$0");
  });

  it("maps internal vehicle fates to readable human labels", () => {
    expect(formatFateLabel("sell_at_origin")).toBe("Sell at Origin");
    expect(formatFateLabel("buy_at_dest")).toBe("Buy at Destination");
    expect(formatFateLabel("ship_open")).toBe("Ship (Open)");
  });
});

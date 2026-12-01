import { describe, expect, it } from "vitest";
import type { TemplateInfo } from "./api";
import { group, runOnlyLabel } from "./TemplateDialog";

const t = (name: string, category: TemplateInfo["category"], form: TemplateInfo["form"]): TemplateInfo => ({
  name,
  title: name,
  category,
  form,
  description: "",
  source: { citation: "", url: "", licence: "" },
  try_first: [],
  needs_data: false,
});

describe("TemplateDialog", () => {
  it("groups by category, keeping order and leaving out empty categories", () => {
    const g = group([t("a", "power", "diagram"), t("b", "water", "model"), t("c", "power", "model")]);
    expect(Object.keys(g)).toEqual(["power", "water"]);
    expect(g.power?.map((x) => x.name)).toEqual(["a", "c"]);
    expect(g.industrial).toBeUndefined();
    expect(group([])).toEqual({});
  });
  it("labels only a model as run-only", () => {
    expect(runOnlyLabel(t("a", "power", "model"))).toBe("run-only: no canvas");
    expect(runOnlyLabel(t("a", "power", "diagram"))).toBeNull();
  });
});

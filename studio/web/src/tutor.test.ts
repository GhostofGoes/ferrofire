import { describe, expect, it } from "vitest";
import { canAsk, DISCLOSURE, initialTutor, lessonOf, showDisclosure } from "./TutorPanel";

describe("TutorPanel", () => {
  it("disclosure_shown_before_first_call", () => {
    expect(showDisclosure(initialTutor)).toBe(true);
    expect(DISCLOSURE).toContain("api.anthropic.com");
    // nothing can be asked until it is acknowledged, even with a key and a question
    expect(canAsk(initialTutor, true, "why?")).toBe(false);
    const acked = { ...initialTutor, acked: true };
    expect(showDisclosure(acked)).toBe(false);
    expect(canAsk(acked, true, "why?")).toBe(true);
  });
  it("build_for_me_defaults_off", () => {
    expect(initialTutor.buildForMe).toBe(false);
  });
  it("needs a key and a question", () => {
    const acked = { ...initialTutor, acked: true };
    expect(canAsk(acked, false, "why?")).toBe(false);
    expect(canAsk(acked, true, "  ")).toBe(false);
  });
  it("maps a lesson diagram to its lesson", () => {
    expect(lessonOf("lesson-tank")).toBe("tank");
    expect(lessonOf("tank")).toBeUndefined();
  });
});

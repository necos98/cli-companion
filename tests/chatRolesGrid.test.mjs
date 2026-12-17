import test from "node:test";
import assert from "node:assert/strict";
import { initialSizes, moveDivider, readSizes, sizedRects } from "../src/lib/gridSizes.ts";
import { paneRects } from "../src/lib/layout.ts";
import { resetRoleOverrides, roleSuggestions } from "../src/lib/chatRoles.ts";
test("role selection keeps staged files and text while inheriting new settings", () => {
  const attachments = [{ id: "file" }];
  const next = resetRoleOverrides({ attachments, text: "ciao", model: "old", effort: "high", mode: "old" });
  assert.deepEqual(next, { attachments, text: "ciao", model: null, effort: null, mode: undefined });
  assert.equal(roleSuggestions({ skill: { kind: "plugin", id: "project-manager" } })[0][0], "Pianifica una release");
  assert.equal(roleSuggestions(undefined)[0][0], "Spiegami il progetto");
});
test("divider movement stays local and survives maximize and restore", () => {
  const base = initialSizes(4);
  const sizes = moveDivider(moveDivider(base, { row: 0, column: 0 }, 20, 10), { row: 0 }, -12, 10);
  assert.deepEqual(base, initialSizes(4));
  assert.deepEqual(readSizes(JSON.stringify(sizes), 4), sizes);
  const group = { order: ["a", "b", "c", "d"], sizes, maximizedTabId: "b" };
  assert.deepEqual(paneRects(group), { b: { top: 0, left: 0, width: 100, height: 100 } });
  assert.deepEqual(paneRects({ ...group, maximizedTabId: null }).c, { left: 0, top: 38, width: 50, height: 62 });
  assert.deepEqual(sizes.widths, [
    [70, 30],
    [50, 50],
  ]);
  assert.deepEqual(moveDivider(sizes, { row: 1, column: 0 }, 100, 25).widths[1], [75, 25]);
});
test("invalid saved layouts are ignored, incomplete rows fill all space", () => {
  const s = initialSizes(5);
  assert.equal(readSizes(JSON.stringify(s), 4), undefined);
  assert.equal(readSizes("?", 4), undefined);
  assert.equal(readSizes(JSON.stringify({ ...s, heights: [101, -1] }), 5), undefined);
  assert.equal(sizedRects(s)[4].width, 50);
});
import { proposalSummary } from "../src/lib/proposalSummary.ts";
test("notification counts only the originating session's open proposals", () => {
  const board = {
    proposals: [
      { source_tab: "a", tasks: [{}, {}] },
      { source_tab: "b", tasks: [{}] },
    ],
    settings_proposals: [],
  };
  const project = { proposals: [{ source_tab: "a" }] };
  assert.deepEqual(proposalSummary("a", board, project), {
    count: 2,
    label: "2 proposte da decidere · 2 task · 1 piano",
  });
  assert.equal(proposalSummary("closed", board, project).label, "");
});

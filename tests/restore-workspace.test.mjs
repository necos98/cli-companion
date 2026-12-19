import { beforeEach, describe, it } from "node:test";
import assert from "node:assert/strict";
import { workspaceBlocks } from "../src/lib/workspaceGroups.ts";
import { uiStore } from "../src/stores/ui.ts";
import { visibleWorkspaces, workspacesStore } from "../src/stores/workspaces.ts";
import { useFakeBackend } from "./support/appModules.mjs";

const ACTIVE = { id: "a", name: "Alfa", group: "Eventi", archived: false };
const ROME = { id: "rome", name: "Team building Roma", group: "Eventi", archived: true };

let calls = [];
/** Come risponde il backend al ripristino. */
let onRestore;

useFakeBackend((command, args) => {
  calls.push([command, args]);
  return command === "set_workspace_archived" ? onRestore(args) : null;
});
const { restoreWorkspace } = await import("../src/app/actions/workspaces.ts");
const { onAssistantUiRequest } = await import("../src/app/assistantRequests.ts");

const visible = () => visibleWorkspaces(workspacesStore.getState()).map((ws) => ws.id);
const replies = () => calls.filter(([command]) => command === "assistant_ui_reply").map(([, args]) => args);
const ask = (workspaceId) =>
  onAssistantUiRequest({ id: "7", action: { kind: "restore-workspace", workspace_id: workspaceId } });

beforeEach(() => {
  calls = [];
  onRestore = ({ archived }) => ({ ...ROME, archived });
  workspacesStore.loaded([ACTIVE, ROME]);
});

describe("ripristinare un workspace archiviato", () => {
  it("lo riporta fra i visibili, nel suo gruppo", async () => {
    assert.deepEqual(visible(), ["a"]);
    await restoreWorkspace("rome");
    assert.deepEqual(calls, [["set_workspace_archived", { workspaceId: "rome", archived: false }]]);
    assert.deepEqual(visible(), ["a", "rome"]);
    const blocks = workspaceBlocks(visibleWorkspaces(workspacesStore.getState()));
    assert.deepEqual(
      blocks.map((block) => [block.name, block.shown.map((ws) => ws.id)]),
      [["Eventi", ["a", "rome"]]],
    );
  });

  it("se il backend rifiuta resta archiviato, e chi l'ha chiesto riceve l'errore", async () => {
    onRestore = () => Promise.reject("impossibile salvare workspaces.json");
    await assert.rejects(restoreWorkspace("rome"), (e) => e === "impossibile salvare workspaces.json");
    assert.deepEqual(visible(), ["a"]);
  });
});

describe("il ripristino chiesto all'assistente", () => {
  it("risponde solo a ripristino avvenuto, e non cambia pagina", async () => {
    let finish;
    onRestore = () => new Promise((resolve) => (finish = resolve));
    uiStore.openSettings("general");
    const asked = ask("rome");
    await new Promise((resolve) => setImmediate(resolve));
    assert.deepEqual(replies(), []);
    finish({ ...ROME, archived: false });
    await asked;
    assert.deepEqual(visible(), ["a", "rome"]);
    assert.deepEqual(replies(), [{ id: "7", reply: { kind: "done" } }]);
    assert.ok(uiStore.getState().settings.open);
  });

  it("un errore del backend è un fallimento, senza i suoi dettagli", async (t) => {
    const logged = t.mock.method(console, "error", () => {});
    onRestore = () => Promise.reject("impossibile salvare C:\\Users\\io\\workspaces.json");
    await ask("rome");
    const [{ reply }] = replies();
    assert.equal(reply.kind, "failed");
    assert.match(reply.reason, /^Il ripristino non è riuscito/);
    assert.doesNotMatch(reply.reason, /workspaces\.json/);
    assert.equal(logged.mock.callCount(), 1);
    assert.deepEqual(visible(), ["a"]);
  });
});

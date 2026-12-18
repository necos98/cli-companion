import { describe, it } from "node:test";
import assert from "node:assert/strict";
import {
  INITIAL_FAVICONS,
  createFaviconsStore,
  faviconSrcOf,
  firstFaviconSrcOf,
  hasFavicon,
  retain,
  setFavicon,
} from "../src/stores/favicons.ts";
import { groupsIn, workspaceBlocks } from "../src/lib/workspaceGroups.ts";

const favicon = (extra = {}) => ({
  revision: "r1",
  mime: "image/png",
  data: "iVBORw0KGgo=",
  source: "public/favicon.png",
  ...extra,
});

describe("stores/favicons: transizioni", () => {
  it("setFavicon memorizza l'URL data: per workspace", () => {
    const s = setFavicon(INITIAL_FAVICONS, "a", favicon());
    assert.equal(faviconSrcOf(s, "a"), "data:image/png;base64,iVBORw0KGgo=");
    assert.equal(faviconSrcOf(s, "b"), undefined);
    assert.ok(hasFavicon(s, "a"));
    assert.ok(!hasFavicon(s, "b"));
  });

  it("la stessa revisione non cambia lo stato, una nuova sì", () => {
    const s = setFavicon(INITIAL_FAVICONS, "a", favicon());
    assert.equal(setFavicon(s, "a", favicon({ source: "favicon.png" })), s);
    const changed = setFavicon(s, "a", favicon({ revision: "r2", data: "AAAA" }));
    assert.notEqual(changed, s);
    assert.equal(faviconSrcOf(changed, "a"), "data:image/png;base64,AAAA");
  });

  it("null toglie la favicon; senza favicon lo stato non cambia", () => {
    const s = setFavicon(INITIAL_FAVICONS, "a", favicon());
    const cleared = setFavicon(s, "a", null);
    assert.equal(faviconSrcOf(cleared, "a"), undefined);
    assert.equal(setFavicon(cleared, "a", null), cleared);
    assert.equal(setFavicon(INITIAL_FAVICONS, "x", null), INITIAL_FAVICONS);
  });

  it("un tipo o un contenuto non mostrabile vale come nessuna favicon", () => {
    const s = setFavicon(INITIAL_FAVICONS, "a", favicon());
    assert.equal(faviconSrcOf(setFavicon(s, "a", favicon({ revision: "r2", mime: "text/html" })), "a"), undefined);
    assert.equal(faviconSrcOf(setFavicon(s, "a", favicon({ revision: "r3", data: 'x" onerror="' })), "a"), undefined);
  });

  it("retain toglie i workspace non più visibili e altrimenti restituisce lo stesso stato", () => {
    let s = setFavicon(INITIAL_FAVICONS, "a", favicon());
    s = setFavicon(s, "b", favicon());
    assert.equal(retain(s, new Set(["a", "b", "c"])), s);
    const kept = retain(s, new Set(["b"]));
    assert.deepEqual(Object.keys(kept.icons), ["b"]);
  });
});

describe("stores/favicons: icona di un gruppo", () => {
  const A = { id: "a" };
  const B = { id: "b" };
  const C = { id: "c" };
  const SRC_A = "data:image/png;base64,AAAA";
  const SRC_B = "data:image/png;base64,BBBB";
  const onlyB = setFavicon(INITIAL_FAVICONS, "b", favicon({ data: "BBBB" }));
  const both = setFavicon(onlyB, "a", favicon({ data: "AAAA" }));

  it("è la favicon del primo membro che ne ha una", () => {
    assert.equal(firstFaviconSrcOf(both, [A, B, C]), SRC_A);
    assert.equal(firstFaviconSrcOf(onlyB, [A, B, C]), SRC_B, "il primo non ce l'ha: vale il secondo");
  });

  it("nessun membro con favicon, o nessun membro: nessuna icona", () => {
    assert.equal(firstFaviconSrcOf(both, [C]), undefined);
    assert.equal(firstFaviconSrcOf(both, []), undefined);
  });

  it("segue l'ordine dei membri e l'arrivo o la scomparsa delle favicon", () => {
    assert.equal(firstFaviconSrcOf(both, [B, A]), SRC_B);
    assert.equal(firstFaviconSrcOf(setFavicon(both, "a", null), [A, B]), SRC_B);
  });

  it("resta la stessa se cambia la favicon di un altro workspace", () => {
    const other = setFavicon(both, "z", favicon({ data: "CCCC" }));
    assert.equal(firstFaviconSrcOf(other, [A, B]), firstFaviconSrcOf(both, [A, B]));
  });

  it("non cambia con la ricerca: conta anche i membri nascosti", () => {
    const members = [
      { ...A, group: "Alfa" },
      { ...B, group: "Alfa" },
    ];
    const [group] = groupsIn(workspaceBlocks(members, [members[1]]));
    assert.deepEqual(group.shown, [members[1]]);
    assert.equal(firstFaviconSrcOf(both, group.members), SRC_A);
  });
});

describe("stores/favicons: archivio", () => {
  it("set e retain notificano solo se lo stato cambia", () => {
    const store = createFaviconsStore();
    let calls = 0;
    store.subscribe(() => calls++);
    store.setFavicon("a", favicon());
    store.setFavicon("a", favicon());
    store.retain(new Set(["a"]));
    assert.equal(calls, 1);
    store.retain(new Set());
    assert.equal(calls, 2);
    assert.equal(faviconSrcOf(store.getState(), "a"), undefined);
  });
});

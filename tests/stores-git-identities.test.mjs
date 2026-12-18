import { describe, it } from "node:test";
import assert from "node:assert/strict";
import {
  INITIAL_GIT_IDENTITIES,
  createGitIdentitiesStore,
  identitiesOf,
  retain,
  setIdentities,
  usersByWorkspace,
  usersOf,
} from "../src/stores/gitIdentities.ts";

const identity = (name, extra = {}) => ({ repo: ".", name, source: "github_user", ...extra });

describe("stores/gitIdentities: transizioni", () => {
  it("memorizza le identità e gli utenti che ne derivano, per workspace", () => {
    const s = setIdentities(INITIAL_GIT_IDENTITIES, "a", [identity("octo"), identity("Octo", { repo: "web" })]);
    assert.equal(identitiesOf(s, "a").length, 2);
    assert.deepEqual(usersOf(s, "a"), [{ name: "octo", verified: true }]);
  });

  it("distingue nessun utente da non ancora letto", () => {
    const s = setIdentities(INITIAL_GIT_IDENTITIES, "a", []);
    assert.deepEqual(usersByWorkspace(s), { a: [] });
    assert.deepEqual([usersOf(s, "a"), usersOf(s, "b")], [[], []]);
    assert.equal(setIdentities(s, "a", []), s);
  });

  it("le stesse identità non cambiano lo stato; nome, provenienza o repository diversi sì", () => {
    const s = setIdentities(INITIAL_GIT_IDENTITIES, "a", [identity("octo")]);
    assert.equal(setIdentities(s, "a", [identity("octo")]), s);
    for (const other of [
      identity("cat"),
      identity("octo", { source: "gh_account" }),
      identity("octo", { repo: "x" }),
    ]) {
      assert.notEqual(setIdentities(s, "a", [other]), s);
    }
  });

  it("il selettore di un workspace senza dati restituisce sempre lo stesso riferimento", () => {
    assert.equal(usersOf(INITIAL_GIT_IDENTITIES, "a"), usersOf(INITIAL_GIT_IDENTITIES, "b"));
    assert.equal(identitiesOf(INITIAL_GIT_IDENTITIES, "a"), identitiesOf(INITIAL_GIT_IDENTITIES, "b"));
  });

  it("retain toglie identità e utenti; niente da togliere = stesso stato", () => {
    let s = setIdentities(INITIAL_GIT_IDENTITIES, "a", [identity("octo")]);
    s = setIdentities(s, "b", []);
    assert.equal(
      retain(s, () => true),
      s,
    );
    const kept = retain(s, (id) => id === "b");
    assert.deepEqual(kept, { identities: { b: [] }, users: { b: [] } });
  });
});

describe("stores/gitIdentities: createGitIdentitiesStore", () => {
  it("notifica solo quando qualcosa cambia davvero", () => {
    const store = createGitIdentitiesStore();
    let notified = 0;
    store.subscribe(() => notified++);
    store.setIdentities("a", [identity("octo")]);
    store.setIdentities("a", [identity("octo")]);
    store.retain(() => true);
    assert.equal(notified, 1);
    store.retain(() => false);
    assert.equal(notified, 2);
    assert.deepEqual(store.getState(), INITIAL_GIT_IDENTITIES);
  });
});

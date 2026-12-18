import { describe, it } from "node:test";
import assert from "node:assert/strict";
import {
  knownUsers,
  sameUser,
  userLabel,
  usersOfIdentities,
  usersSearchText,
  usersTooltip,
} from "../src/lib/workspaceUsers.ts";

const identity = (repo, name, source) => ({ repo, name, source });
const login = (name) => ({ name, verified: true });
const named = (name) => ({ name, verified: false });

describe("utenti di un workspace", () => {
  it("solo un user.name senza riscontro non è un login verificato", () => {
    for (const source of ["github_user", "noreply_email", "gh_account"]) {
      assert.deepEqual(usersOfIdentities([identity(".", "octo", source)]), [login("octo")], source);
    }
    assert.deepEqual(usersOfIdentities([identity(".", "Octo Cat", "user_name")]), [named("Octo Cat")]);
    assert.deepEqual(usersOfIdentities([]), []);
  });

  it("i repository con lo stesso utente danno un utente solo; i login vengono prima", () => {
    const users = usersOfIdentities([
      identity("api", "Octo Cat", "user_name"),
      identity("docs", "octo", "github_user"),
      identity("web", "OCTO", "noreply_email"),
      identity("www", "octo-work", "gh_account"),
    ]);
    assert.deepEqual(users, [login("octo"), login("octo-work"), named("Octo Cat")]);
  });

  it("un login e un'identità git con lo stesso nome restano distinti", () => {
    assert.equal(sameUser(login("octo"), login("Octo")), true);
    assert.equal(sameUser(login("octo"), named("octo")), false);
    assert.equal(userLabel(login("octo")), "@octo");
    assert.equal(userLabel(named("octo")), "octo");
  });

  it("gli utenti di tutti i workspace: senza doppioni, login e poi identità, in ordine alfabetico", () => {
    const users = { a: [login("zeta"), named("Beta")], b: [login("alfa")], c: [], d: [login("Zeta"), named("Alfa")] };
    assert.deepEqual(
      knownUsers(users).map((u) => userLabel(u).toLowerCase()),
      ["@alfa", "@zeta", "alfa", "beta"],
    );
    assert.deepEqual(knownUsers({}), []);
  });

  it("il testo per la ricerca è ciò che si vede; un workspace non ancora letto non ne ha", () => {
    assert.equal(usersSearchText([login("octo"), named("Octo Cat")]), "@octo Octo Cat");
    assert.equal(usersSearchText([]), "");
    assert.equal(usersSearchText(undefined), "");
  });
});

describe("tooltip dell'utente", () => {
  it("dice da dove viene; per la root non nomina il repository", () => {
    assert.equal(
      usersTooltip([identity(".", "octo", "github_user")]),
      "Utente GitHub octo: da github.user nella configurazione git",
    );
    assert.equal(
      usersTooltip([identity(".", "Octo Cat", "user_name")]),
      "Identità git Octo Cat: user.name della configurazione git, non verificato come account GitHub",
    );
  });

  it("con più repository dice quali, una riga per utente e provenienza", () => {
    const lines = usersTooltip([
      identity("api", "octo", "github_user"),
      identity("docs", "Octo Cat", "user_name"),
      identity("web", "octo", "github_user"),
      identity("www", "octo", "noreply_email"),
    ]).split("\n");
    assert.deepEqual(lines, [
      "Utente GitHub octo: da github.user nella configurazione git (api, web)",
      "Utente GitHub octo: dall'email noreply di GitHub configurata in git (www)",
      "Identità git Octo Cat: user.name della configurazione git, non verificato come account GitHub (docs)",
    ]);
  });
});

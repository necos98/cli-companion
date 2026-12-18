import { describe, it } from "node:test";
import assert from "node:assert/strict";
import {
  accountsProblem,
  filterRepositories,
  folderOf,
  isWarning,
  linkedText,
  linkRequest,
  linkSummary,
  needsAddressCheck,
  newLinkDraft,
  replacement,
  replacementKey,
  suggestedRepoName,
  withAccount,
  withAddress,
  withAddressCheck,
} from "../src/lib/gitLink.ts";
import { EMPTY_LOCATION } from "../src/lib/workspaceLocation.ts";

const APP = "https://github.com/octo/app.git";
const OLD = "https://github.com/octo/old.git";
const typed = (address = APP) => withAddress(newLinkDraft("app"), address);
const repository = (full_name) => ({
  full_name,
  address: `https://github.com/${full_name}.git`,
  private: true,
  can_push: true,
});

describe("richiesta di collegamento", () => {
  it("un indirizzo scritto, senza spazi attorno e con l'account scelto", () => {
    const draft = { ...typed(`  ${APP} `), addressAccount: "octo" };
    const target = { kind: "existing", address: APP, account: "octo" };
    assert.deepEqual(linkRequest(draft, null), { ok: true, request: { target, replace: null } });
  });

  it("un repository scelto usa l'account con cui è stato elencato", () => {
    const draft = { ...withAccount(newLinkDraft("app"), "octo"), mode: "pick" };
    assert.equal(linkRequest(draft, null).ok, false);
    const choice = linkRequest({ ...draft, picked: repository("acme/app") }, null);
    assert.deepEqual(choice.request.target, {
      kind: "existing",
      address: "https://github.com/acme/app.git",
      account: "octo",
    });
  });

  it("un repository nuovo è privato e dell'account, se non si sceglie altro", () => {
    const draft = { ...withAccount(newLinkDraft("Il mio sito è"), "octo"), mode: "create" };
    assert.deepEqual(linkRequest(draft, null).request.target, {
      kind: "create",
      account: "octo",
      owner: "octo",
      name: "Il-mio-sito-e",
      private: true,
    });
    const other = linkRequest({ ...draft, owner: "acme", private: false }, null).request.target;
    assert.deepEqual([other.owner, other.private], ["acme", false]);
  });

  it("dice che cosa manca", () => {
    const create = { ...newLinkDraft(""), mode: "create" };
    for (const draft of [typed(" "), create, { ...create, account: "octo" }]) {
      const choice = linkRequest(draft, null);
      assert.equal(choice.ok, false);
      assert.notEqual(choice.error, "");
    }
  });
});

describe("cambio di origin", () => {
  it("chiede conferma, e la richiesta porta l'indirizzo confermato", () => {
    assert.equal(linkRequest(typed(), OLD).ok, false);
    const change = replacement(typed(), OLD);
    assert.deepEqual(change, { from: OLD, to: APP });
    const choice = linkRequest({ ...typed(), confirmed: replacementKey(change) }, OLD);
    assert.equal(choice.request.replace, OLD);
  });

  it("la conferma di un cambio non vale per un altro", () => {
    const confirmed = replacementKey(replacement(typed(), OLD));
    assert.equal(linkRequest({ ...typed("https://github.com/octo/altro.git"), confirmed }, OLD).ok, false);
    assert.equal(linkRequest({ ...typed(), confirmed }, "https://example.com/x.git").ok, false);
  });

  it("lo stesso indirizzo non è un cambio", () => {
    assert.equal(replacement(typed(), APP), null);
    assert.equal(linkRequest(typed(), APP).request.replace, null);
  });
});

describe("account proposto per un indirizzo", () => {
  const check = (account, account_problem = null) => ({ account, account_problem });

  it("si cerca una volta per indirizzo", () => {
    assert.equal(needsAddressCheck(typed("")), false);
    assert.equal(needsAddressCheck(typed()), true);
    const checked = withAddressCheck(typed(), APP, check("octo"));
    assert.deepEqual([needsAddressCheck(checked), checked.addressAccount], [false, "octo"]);
    assert.equal(needsAddressCheck(withAddress(checked, OLD)), true);
    assert.equal(withAddress(checked, OLD).addressAccount, null);
  });

  it("non sostituisce l'account scelto dall'utente", () => {
    const draft = { ...typed(), addressAccount: "octo-work", accountChosen: true };
    assert.equal(withAddressCheck(draft, APP, check("octo")).addressAccount, "octo-work");
  });

  it("una risposta per un indirizzo già cambiato si scarta", () => {
    const draft = typed(OLD);
    assert.equal(withAddressCheck(draft, APP, check("octo")), draft);
  });

  it("conserva il motivo per cui un account non si trova", () => {
    assert.equal(withAddressCheck(typed(), APP, check(null, "Nessun account")).accountProblem, "Nessun account");
  });
});

describe("cartella da leggere", () => {
  const windows = (winPath) => folderOf({ ...EMPTY_LOCATION, kind: "windows", winPath });
  const wsl = (wslPath) => folderOf({ ...EMPTY_LOCATION, kind: "wsl", distro: "Ubuntu", wslPath });

  it("nessuna finché il percorso non c'è", () => {
    assert.equal(windows(" "), null);
    assert.equal(wsl(""), null);
  });

  it("un percorso WSL conta solo in forma Linux", () => {
    assert.equal(wsl("C:\\Projects\\app"), null);
    assert.deepEqual(wsl("/home/u/app"), { kind: "wsl", path: "/home/u/app", distro: "Ubuntu" });
    assert.equal(windows("C:\\Projects\\app").path, "C:\\Projects\\app");
  });
});

describe("testi", () => {
  const link = (over) => ({ repo: ".", git: true, origin: null, user: null, locked: null, ...over });

  it("ogni stato della cartella si distingue", () => {
    assert.equal(linkSummary(link({ origin: APP })), APP);
    const texts = [link({}), link({ git: false }), link({ locked: "non leggibile" })].map(linkSummary);
    assert.equal(new Set(texts).size, 3);
  });

  it("senza gh l'indirizzo scritto a mano resta una strada", () => {
    for (const status of ["gh_missing", "gh_outdated", "gh_not_authenticated"]) {
      assert.match(accountsProblem({ status }), /indirizzo scritto a mano/);
    }
    assert.equal(accountsProblem({ status: "ok", accounts: [] }), null);
  });

  it("l'esito dice dove e che cosa resta da fare", () => {
    assert.equal(linkedText(APP, []), `Cartella collegata a ${APP}.`);
    assert.match(linkedText(APP, ["separate_history"]), /storia diversa/);
    assert.equal(isWarning(["history_adopted", "already_created"]), false);
    assert.equal(isWarning(["history_adopted", "read_only_account"]), true);
  });

  it("il nome proposto è valido per GitHub", () => {
    assert.equal(suggestedRepoName("Città & paesi"), "Citta-paesi");
    assert.equal(suggestedRepoName("--sito.git"), "sito");
    assert.equal(suggestedRepoName("日本"), "");
  });

  it("il filtro cerca tutte le parole nel nome completo", () => {
    const list = [repository("octo/app"), repository("acme/sito-app"), repository("acme/api")];
    const names = (query) => filterRepositories(list, query).map((r) => r.full_name);
    assert.deepEqual(names("acme APP"), ["acme/sito-app"]);
    assert.equal(filterRepositories(list, " "), list);
  });
});

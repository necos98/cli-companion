import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { breadcrumbSegments, joinNativePath } from "../src/lib/filePaths.ts";

describe("filePaths: joinNativePath", () => {
  it("nei workspace Windows usa il backslash", () => {
    assert.equal(joinNativePath("windows", "C:\\proj", "src/lib/a.ts"), "C:\\proj\\src\\lib\\a.ts");
  });

  it("nei workspace locali su Linux (radice POSIX) usa la barra", () => {
    assert.equal(joinNativePath("windows", "/home/u/proj", "src/lib/a.ts"), "/home/u/proj/src/lib/a.ts");
    assert.equal(joinNativePath("windows", "/", "a.ts"), "/a.ts");
  });

  it("nei workspace WSL usa la barra", () => {
    assert.equal(joinNativePath("wsl", "/home/u/proj", "src/lib/a.ts"), "/home/u/proj/src/lib/a.ts");
  });

  it("toglie i separatori finali della radice", () => {
    assert.equal(joinNativePath("windows", "C:\\proj\\", "a.ts"), "C:\\proj\\a.ts");
    assert.equal(joinNativePath("windows", "C:\\proj/", "a.ts"), "C:\\proj\\a.ts");
    assert.equal(joinNativePath("wsl", "/home/u/proj/", "a.ts"), "/home/u/proj/a.ts");
  });

  it("una radice di unita' o di filesystem resta assoluta", () => {
    assert.equal(joinNativePath("windows", "C:\\", "a.ts"), "C:\\a.ts");
    assert.equal(joinNativePath("wsl", "/", "a.ts"), "/a.ts");
  });

  it("un sotto-repository si somma alla radice del workspace", () => {
    assert.equal(joinNativePath("windows", "C:\\proj", "packages/web"), "C:\\proj\\packages\\web");
    assert.equal(joinNativePath("wsl", "/home/u/proj", "packages/web"), "/home/u/proj/packages/web");
  });

  it("un percorso relativo vuoto o '.' e' la radice, com'e'", () => {
    for (const rel of ["", ".", "./"]) {
      assert.equal(joinNativePath("windows", "C:\\proj\\", rel), "C:\\proj\\");
      assert.equal(joinNativePath("wsl", "/home/u/proj", rel), "/home/u/proj");
    }
  });

  it("ignora un './' iniziale", () => {
    assert.equal(joinNativePath("wsl", "/p", "./src"), "/p/src");
  });
});

describe("filePaths: breadcrumbSegments", () => {
  it("da' un segmento per componente con il percorso cumulativo", () => {
    assert.deepEqual(breadcrumbSegments("src-tauri/src/pty/mod.rs"), [
      { name: "src-tauri", path: "src-tauri" },
      { name: "src", path: "src-tauri/src" },
      { name: "pty", path: "src-tauri/src/pty" },
      { name: "mod.rs", path: "src-tauri/src/pty/mod.rs" },
    ]);
  });

  it("un file della radice ha un solo segmento; un percorso vuoto nessuno", () => {
    assert.deepEqual(breadcrumbSegments("README.md"), [{ name: "README.md", path: "README.md" }]);
    assert.deepEqual(breadcrumbSegments(""), []);
  });
});

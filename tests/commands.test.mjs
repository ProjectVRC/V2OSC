import test from "node:test";
import assert from "node:assert/strict";
import { match } from "../web/commands.js";

const controls = ["Bool", "Float", "Int"].map((type, i) => ({
  name: ["Hat", "Tint", "Style"][i],
  input: { type, address: "/" + i },
}));
const avatar = { id: "A", controls };
const live = { avatar: "A", generation: 3, values: { "/0": true } };
const run = (text, list = [avatar]) => match(text, list, live, () => "Fox");

test("wake word, punctuation and boolean state", () => {
  assert.throws(() => run("hat on"));
  assert.equal(run("Computer, hat on!").value, true);
  assert.equal(run("computer hat").value, false);
  assert.throws(() => run("computer hat off please"));
});
test("numbers respect parameter types", () => {
  assert.equal(run("computer set tint to forty two percent").value, 0.42);
  assert.equal(run("computer tint 45%").value, 0.45);
  assert.equal(run("computer style 45").value, 45);
  assert.throws(() => run("computer tint 101"));
});
test("only explicit unique aliases can switch avatars", () => {
  assert.deepEqual(run("computer wear fox"), { id: "A", value: null, index: null, generation: 3 });
  assert.throws(() => run("computer switch to fox", [avatar, { id: "B", controls: [] }]), /Ambiguous/);
});
test("reject duplicate and inactive controls", () => {
  assert.throws(
    () => run("computer hat on", [{ ...avatar, controls: controls.concat(controls) }]),
    /Ambiguous/,
  );
  assert.throws(() => run("computer hat on", [{ ...avatar, id: "B" }]));
});

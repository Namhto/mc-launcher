// The ESLint rule that keeps words for the player out of the code of the UI. They belong in
// text/en/ui.json, and `say` of src/text/say.ts gives them out.
//
// Whatever is drawn as text, or read out by a screen reader, is one for sure. Anywhere else a text is
// taken for one when it looks like it: it begins like a sentence or a label, it ends like a sentence,
// or it puts words around a value.

const LETTER = /\p{L}/u;
const LIKE_A_LABEL = /^\s*\p{Lu}\p{Ll}/u;
const LIKE_A_SENTENCE = /\p{L}[^\n]* [^\n]*\p{L}[.!?]$/u;
const WORD_BESIDE_A_VALUE = /\s\p{L}{2,}|\p{L}{2,}\s/u;

/** The attributes whose value a player sees or hears, on an element or on a component of ours. */
const SPOKEN = /^(aria-(label|description|placeholder|roledescription|valuetext)|title|alt|placeholder|label)$/;

/** What only passes its value on, so that what counts is where that goes. */
const PASSES_ON = new Set([
  "ConditionalExpression",
  "LogicalExpression",
  "TemplateLiteral",
  "JSXExpressionContainer",
  "TSAsExpression",
  "TSSatisfiesExpression",
  "TSNonNullExpression",
]);

/** Where the value of an expression ends up: the first thing around it that does something with it. */
function goal(node) {
  let at = node;
  while (PASSES_ON.has(at.parent.type) || (at.parent.type === "BinaryExpression" && at.parent.operator === "+")) {
    at = at.parent;
  }
  return { value: at, parent: at.parent };
}

/** Whether the value is for the program alone: a comparison, a name of a module, an error. */
function isForTheProgram({ value, parent }) {
  switch (parent.type) {
    case "BinaryExpression":
    case "SwitchCase":
    case "ImportDeclaration":
    case "ExportAllDeclaration":
    case "ExportNamedDeclaration":
    case "ImportExpression":
    case "TSLiteralType":
    case "MemberExpression":
      return true;
    case "Property":
      return parent.key === value;
    case "NewExpression":
      return /Error$/.test(parent.callee.name ?? "");
    case "ExpressionStatement":
      return parent.directive !== undefined;
    default:
      return false;
  }
}

/** Whether these pieces of one text are words for the player. `around` says that values stand between. */
function isForThePlayer(node, pieces, around) {
  const to = goal(node);
  if (to.parent.type === "JSXElement" || to.parent.type === "JSXFragment") {
    return pieces.some((piece) => LETTER.test(piece));
  }
  if (to.parent.type === "JSXAttribute") {
    if (SPOKEN.test(to.parent.name.name)) return pieces.some((piece) => LETTER.test(piece));
    // The class, the lines of a drawing and the like. A component of ours may show what it is given.
    const element = to.parent.parent.name;
    if (element.type === "JSXIdentifier" && /^[a-z]/.test(element.name)) return false;
  }
  if (isForTheProgram(to)) return false;
  return (
    LIKE_A_LABEL.test(pieces[0]) ||
    LIKE_A_SENTENCE.test(pieces.join("x")) ||
    (around && pieces.some((piece) => WORD_BESIDE_A_VALUE.test(piece)))
  );
}

/** @type {import("eslint").Rule.RuleModule} */
export const ownText = {
  meta: {
    type: "problem",
    schema: [],
    messages: { own: "Words for the player come from text/en/ui.json: say(\"...\")." },
  },
  create(context) {
    const report = (node) => context.report({ node, messageId: "own" });
    return {
      JSXText(node) {
        if (LETTER.test(node.value)) report(node);
      },
      Literal(node) {
        if (typeof node.value === "string" && isForThePlayer(node, [node.value], false)) report(node);
      },
      TemplateLiteral(node) {
        const pieces = node.quasis.map((piece) => piece.value.cooked ?? "");
        if (isForThePlayer(node, pieces, node.expressions.length > 0)) report(node);
      },
    };
  },
};

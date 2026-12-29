// The ESLint rule that keeps the UI from adding a listener to an element after the page was drawn.
//
// React runs `useEffect` a moment after it has drawn. Until then the element is on the screen and hears nothing,
// so whatever a player or a test does in that moment is lost. `useLayoutEffect` runs before anybody can see the
// element. The window and the document are there all the time, and their listeners may come later.

const ALWAYS_THERE = new Set(["window", "document"]);

const isFunction = (node) => node.type === "ArrowFunctionExpression" || node.type === "FunctionExpression";

/** Whether a call is one of `useEffect`, also as `React.useEffect`. */
const isEffect = ({ callee }) => (callee.type === "MemberExpression" ? callee.property.name : callee.name) === "useEffect";

export const listenAtOnce = {
  meta: {
    type: "problem",
    docs: { description: "Listen to an element from the moment it is on the screen." },
    messages: { late: "The element is on the screen before this listener is there. Add it in useLayoutEffect." },
    schema: [],
  },
  create(context) {
    return {
      'CallExpression[callee.property.name="addEventListener"]'(node) {
        const target = node.callee.object;
        if (target.type === "Identifier" && ALWAYS_THERE.has(target.name)) return;
        const around = context.sourceCode.getAncestors(node);
        const isLate = around.some(
          (one, at) => isFunction(one) && around[at - 1]?.type === "CallExpression" && around[at - 1].arguments[0] === one && isEffect(around[at - 1]),
        );
        if (isLate) context.report({ node, messageId: "late" });
      },
    };
  },
};

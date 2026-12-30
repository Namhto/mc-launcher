import "./withOptions.css";

/**
 * A sentence that names options of Java. The window would break one right behind its hyphen, and then nobody sees any more
 * where it begins: it goes into the next line as a whole.
 */
export const WithOptions = ({ children }: { children: string }) =>
  children.split(/(\s+)/).map((word, at) =>
    /^-\S/.test(word) ? (
      <span key={at} className="with-options">
        {word}
      </span>
    ) : (
      word
    ),
  );

// What the browser has for AI tools in it (WebMCP). It's young and changes often, and no other file of ours knows its names:
// when it changes, it changes here.
//
// It's `document.modelContext` where browsers try it out now. The newest proposal calls it `toolManager`, on the window, says the
// same with other words, and wants to know what a tool answers.

/** Whether this browser has it, and so whether there's anything to do at all. */
export const hasTools = () => typeof document.modelContext?.registerTool === 'function' || typeof window.toolManager?.registerTool === 'function';

const effect = ({ readOnlyHint, consequentialHint }) => (readOnlyHint ? 'none' : consequentialHint ? 'consequential' : 'modifies');

/** Offer a tool until `signal` says that it's over. `run` gets what the tool was given and a signal for when nobody waits for
 * it any more, and gives what to answer. */
export async function offerTool({ name, title, description, inputSchema, annotations }, run, signal) {
  const execute = (input, { signal: stop } = {}) => run(input ?? {}, stop);
  const { modelContext } = document;
  if (modelContext) return modelContext.registerTool({ name, title, description, inputSchema, annotations, execute }, { signal });
  return window.toolManager.registerTool({
    name,
    execute,
    naturalLanguageProperties: {
      title, description, inputSchema,
      outputSchema: { type: 'object' },
      annotations: { effectHint: effect(annotations), outputTrustHint: annotations.untrustedContentHint ? 'untrusted' : 'trusted' },
    },
  }, { signal });
}

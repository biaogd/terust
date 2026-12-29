type Queries = [string, string, string, string, string, string, string];
type Actions = [string, string, string, string, string];

export declare const commands: {
  reuse: [...Queries, ...Queries];
  click: [...Actions, ...Actions];
};

import * as vscode from "vscode";
import {
  LanguageClient,
  type LanguageClientOptions,
  type ServerOptions,
} from "vscode-languageclient/node";

let client: LanguageClient | undefined;

export async function activate(context: vscode.ExtensionContext): Promise<void> {
  context.subscriptions.push(
    vscode.workspace.onDidChangeConfiguration(async (change) => {
      if (change.affectsConfiguration("mcman.path")) {
        await deactivate();
        await startServer();
      }
    }),
  );

  await startServer();
}

export async function deactivate(): Promise<void> {
  const running = client;
  client = undefined;

  if (running?.isRunning()) {
    await running.stop();
  }
}

async function startServer(): Promise<void> {
  const command = vscode.workspace
    .getConfiguration("mcman")
    .get<string>("path", "mcman");
  const server: ServerOptions = { command, args: ["lsp"] };
  const options: LanguageClientOptions = {
    documentSelector: [{ scheme: "file", language: "mcman-kdl" }],
  };
  client = new LanguageClient("mcman", "mcman", server, options);

  try {
    await client.start();
  } catch (error) {
    await vscode.window.showErrorMessage(
      `Could not run \`${command} lsp\`: ${error}. Set mcman.path to the program.`,
    );
  }
}

import * as vscode from "vscode";
import {
  LanguageClient,
  type LanguageClientOptions,
  type ServerOptions,
} from "vscode-languageclient/node";

const manifestName = "mcman.kdl";
const manifestLanguage = "mcman-kdl";
const claimed = new WeakSet<vscode.TextDocument>();

let client: LanguageClient | undefined;

export async function activate(context: vscode.ExtensionContext): Promise<void> {
  context.subscriptions.push(
    vscode.workspace.onDidOpenTextDocument(attach),
    vscode.workspace.onDidChangeConfiguration(async (change) => {
      if (change.affectsConfiguration("mcman.path")) {
        await deactivate();
        await attachToOpenDocuments();
      }
    }),
  );

  await attachToOpenDocuments();
}

async function attachToOpenDocuments(): Promise<void> {
  await Promise.all(vscode.workspace.textDocuments.map(attach));
}

async function attach(document: vscode.TextDocument): Promise<void> {
  const isManifest = document.uri.path.endsWith(`/${manifestName}`);

  if (document.uri.scheme !== "file" || (!isManifest && document.languageId !== manifestLanguage)) {
    return;
  }
  if (!claimed.has(document)) {
    claimed.add(document);
    if (document.languageId !== manifestLanguage) {
      await vscode.languages.setTextDocumentLanguage(document, manifestLanguage);
    }
  }
  if (!client) {
    await startServer();
  }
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
    documentSelector: [
      { scheme: "file", language: manifestLanguage },
      { scheme: "file", pattern: `**/${manifestName}` },
    ],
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

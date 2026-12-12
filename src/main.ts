import './desktop/process-shim';

import { ApplicationRef, enableProdMode } from '@angular/core';
import { platformBrowserDynamic } from '@angular/platform-browser-dynamic';

import { AppModule } from './app/app.module';
import { AppConfig } from './environments/environment';
import { installTauriBridge, registerTauriChangeRunner } from './desktop/tauri-bridge';

// Electron exposes this API from node/preload.js. Tauri installs the same
// contract here so the Angular application does not need runtime-specific calls.
const isTauriRuntime = installTauriBridge();

if (AppConfig.production) {
  enableProdMode();
}

// SPIKE (zoneless): IPC callbacks arrive outside Angular's event/signal
// scheduling, so (a) the Tauri bridge runner and (b) the Electron wrapper
// below run the delivery callbacks and then tick change detection once.
// The guard prevents nested ticks if a handler synchronously dispatches.
let appRef: ApplicationRef | null = null;
let tickInProgress = false;
const tickOnce = (): void => {
  if (appRef === null || tickInProgress) {
    return;
  }
  tickInProgress = true;
  try {
    appRef.tick();
  } finally {
    tickInProgress = false;
  }
};

if (!isTauriRuntime && (window as any).myElectron?.receiveFromMain) {
  // Electron preload callbacks have no Angular-aware dispatcher; wrap them
  // before bootstrap so every registration goes through tickOnce(). Tauri
  // skips this because dispatchToAngular batches through the runner instead.
  const electronReceive = (window as any).myElectron.receiveFromMain.bind((window as any).myElectron);
  (window as any).myElectron.receiveFromMain = (channel: string, callback: (...args: unknown[]) => void): void => {
    electronReceive(channel, (...args: unknown[]) => {
      callback(...args);
      tickOnce();
    });
  };
}

platformBrowserDynamic()
  .bootstrapModule(AppModule, { applicationProviders: [provideZoneChangeDetection()], preserveWhitespaces: false,})
  .then((moduleRef) => {
    appRef = moduleRef.injector.get(ApplicationRef);
    // Tauri event dispatch runs the subscriber callbacks and then ticks
    // once, so replies (face index updates, progress, ...) render
    // immediately instead of on the next user interaction.
    registerTauriChangeRunner((fn) => {
      fn();
      tickOnce();
    });
  })
  .catch(err => console.error(err));

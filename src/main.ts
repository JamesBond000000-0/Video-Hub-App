import './desktop/process-shim';

import { NgZone, enableProdMode, provideZoneChangeDetection } from '@angular/core';
import { platformBrowserDynamic } from '@angular/platform-browser-dynamic';

import { AppModule } from './app/app.module';
import { AppConfig } from './environments/environment';
import { installTauriBridge, registerTauriZoneRunner } from './desktop/tauri-bridge';

// Electron exposes this API from node/preload.js. Tauri installs the same
// contract here so the Angular application does not need runtime-specific calls.
installTauriBridge();

if (AppConfig.production) {
  enableProdMode();
}

platformBrowserDynamic()
  .bootstrapModule(AppModule, { applicationProviders: [provideZoneChangeDetection()], preserveWhitespaces: false,})
  .then((moduleRef) => {
    // Route Tauri event dispatch through the Angular zone so replies
    // (face index updates, progress, ...) trigger change detection
    // immediately instead of on the next user interaction.
    const zone = moduleRef.injector.get(NgZone);
    registerTauriZoneRunner((fn) => zone.run(fn));
  })
  .catch(err => console.error(err));

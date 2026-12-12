import { Component, input, output, ChangeDetectionStrategy } from '@angular/core';

import type { SettingsButtonKey, SettingsButtonsType } from '../../common/settings-buttons';

@Component({
  standalone: false,
  selector: 'app-button',
  templateUrl: './button.component.html',
  changeDetection: ChangeDetectionStrategy.Eager,
  styleUrls: [
    '../buttons.scss',
    './button.component.scss'
  ]
})
export class ButtonComponent {

  readonly button = input<SettingsButtonKey>();
  readonly settingsButtons = input<SettingsButtonsType>();
  readonly neverDarkMode = input<boolean>();

  readonly toggleButton = output<string>();

  constructor() { }
}

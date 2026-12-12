import { Component, input, output, ChangeDetectionStrategy } from '@angular/core';
import type { SettingsButtonsType } from '../../common/settings-buttons';

@Component({
  standalone: false,
  selector: 'app-star-filter',
  templateUrl: './star-filter.component.html',
  changeDetection: ChangeDetectionStrategy.Eager,
  styleUrls: ['../resolution.scss']
})
export class StarFilterComponent {

  readonly newStarFilterSelected = output<any>();

  readonly settingsButtons = input<SettingsButtonsType>();
  readonly starLeftBound = input<number>();
  readonly starRatingFreqArr = input<number[]>();
  readonly starRatingNames = input<string[]>();
  readonly starRightBound = input<number>();

  constructor() { }

}

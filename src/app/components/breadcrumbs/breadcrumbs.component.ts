import { Component, input, output, ChangeDetectionStrategy } from '@angular/core';
import { breadcrumbsAppear, breadcrumbWordAppear } from '../../common/animations';

import type { AppStateInterface } from '../../common/app-state';
import type { SettingsButtonsType } from '../../common/settings-buttons';

@Component({
  standalone: false,
  selector: 'app-breadcrumbs',
  templateUrl: './breadcrumbs.component.html',
  styleUrls: ['./breadcrumbs.component.scss'],
  changeDetection: ChangeDetectionStrategy.Eager,
  animations: [breadcrumbWordAppear, breadcrumbsAppear]
})
export class BreadcrumbsComponent {

  readonly breadcrumbHomeIconClick = output<any>();
  readonly handleBbreadcrumbClicked = output<number>();

  readonly appState = input<AppStateInterface>();
  readonly settingsButtons = input<SettingsButtonsType>();
  readonly folderViewNavigationPath = input();

  constructor() { }

}

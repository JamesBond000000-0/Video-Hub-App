import { ChangeDetectionStrategy, Component, input } from '@angular/core';

@Component({
  standalone: false,
  changeDetection: ChangeDetectionStrategy.OnPush,
  selector: 'app-icon',
  templateUrl: './icon.component.html',
  styleUrls: ['./icon.component.scss',
              '../../fonts/icons.scss']
})
export class IconComponent {

  readonly icon = input<string>();

  constructor() { }

}

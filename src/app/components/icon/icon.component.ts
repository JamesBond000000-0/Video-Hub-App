import { Component, input, ChangeDetectionStrategy } from '@angular/core';

@Component({
  standalone: false,
  selector: 'app-icon',
  templateUrl: './icon.component.html',
  changeDetection: ChangeDetectionStrategy.Eager,
  styleUrls: ['./icon.component.scss',
              '../../fonts/icons.scss']
})
export class IconComponent {

  readonly icon = input<string>();

  constructor() { }

}

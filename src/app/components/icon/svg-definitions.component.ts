import { ChangeDetectionStrategy, Component } from '@angular/core';

@Component({
  standalone: false,
  changeDetection: ChangeDetectionStrategy.OnPush,
  selector: 'app-svg-definitions',
  templateUrl: './svg-definitions.component.html'
})
export class SvgDefinitionsComponent {}

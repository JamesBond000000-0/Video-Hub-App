import { Component, Inject, ChangeDetectionStrategy } from '@angular/core';
import { MAT_DIALOG_DATA } from '@angular/material/dialog';

import type { DialogData } from './modal.service';

@Component({
  standalone: false,
  selector: 'app-modal',
  templateUrl: './modal.component.html',
  changeDetection: ChangeDetectionStrategy.Eager,
  styleUrls: ['./modal.component.scss'],
})
export class ModalComponent {

  constructor(
    @Inject(MAT_DIALOG_DATA) public data: DialogData
  ) { }

}
